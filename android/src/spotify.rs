//! Импорт плейлистов, альбомов и списков треков из Spotify в Яндекс Музыку (Волна).
//! Поддерживает публичные ссылки `open.spotify.com/playlist|album|track/...`, URI `spotify:...`
//! и обычный текстовый список `Исполнитель — Название` (подходит для приватных плейлистов и радио).

use reqwest::blocking::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;
use yamusic_core::api::{Api, Playlist, Res, Track};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpotifyKind {
    Playlist,
    Album,
    Track,
}

impl SpotifyKind {
    fn as_str(&self) -> &'static str {
        match self {
            SpotifyKind::Playlist => "playlist",
            SpotifyKind::Album => "album",
            SpotifyKind::Track => "track",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyEntry {
    pub artist: String,
    pub title: String,
}

impl SpotifyEntry {
    pub fn query(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} {}", self.artist, self.title)
        }
    }
}

/// Извлекает тип и ID из ссылки `https://open.spotify.com/playlist/<id>?si=...`
/// или URI `spotify:playlist:<id>`.
pub fn parse_spotify_target(raw: &str) -> Option<(SpotifyKind, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let rest = if let Some(uri) = s.strip_prefix("spotify:") {
        uri
    } else if let Some(idx) = s.find("open.spotify.com/") {
        &s[idx + "open.spotify.com/".len()..]
    } else {
        return None;
    };
    let clean = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = clean.split(['/', ':']).filter(|p| !p.is_empty());
    let first = parts.next()?;
    let (kind_str, id) = if first.starts_with("intl-") {
        (parts.next()?, parts.next()?)
    } else {
        (first, parts.next()?)
    };
    let kind = match kind_str {
        "playlist" => SpotifyKind::Playlist,
        "album" => SpotifyKind::Album,
        "track" => SpotifyKind::Track,
        _ => return None,
    };
    let valid_id = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    valid_id.then(|| (kind, id.to_string()))
}

/// Разбирает текстовый список треков (`Исполнитель — Название` на каждой строке).
pub fn parse_text_tracks(raw: &str) -> Vec<SpotifyEntry> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            // Убираем возможную нумерацию `1. ` или `1) `.
            let line = line
                .split_once(". ")
                .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
                .map(|(_, rest)| rest)
                .unwrap_or(line);
            for sep in [" — ", " – ", " - ", "\t"] {
                if let Some((artist, title)) = line.split_once(sep) {
                    let (a, t) = (artist.trim(), title.trim());
                    if !t.is_empty() {
                        return Some(SpotifyEntry {
                            artist: a.to_string(),
                            title: t.to_string(),
                        });
                    }
                }
            }
            // Если разделителя нет — ищем строку целиком.
            Some(SpotifyEntry { artist: String::new(), title: line.to_string() })
        })
        .take(300)
        .collect()
}

/// Загружает список треков с публичной embed-страницы Spotify (`__NEXT_DATA__`),
/// без необходимости в API-ключе или пароле.
pub fn fetch_spotify_embed(kind: &SpotifyKind, id: &str) -> Res<(String, Vec<SpotifyEntry>)> {
    let url = format!("https://open.spotify.com/embed/{}/{}", kind.as_str(), id);
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("http: {e}"))?;
    let html = client
        .get(&url)
        .send()
        .map_err(|e| format!("Spotify недоступен: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Spotify HTTP: {e}"))?
        .text()
        .map_err(|e| format!("ответ Spotify: {e}"))?;
    parse_embed_html(&html)
}

pub fn parse_embed_html(html: &str) -> Res<(String, Vec<SpotifyEntry>)> {
    let marker = r#"id="__NEXT_DATA__" type="application/json">"#;
    let start = html.find(marker).ok_or("Не найдены данные Spotify на странице (проверьте, что плейлист публичный)")?;
    let after = &html[start + marker.len()..];
    let end = after.find("</script>").ok_or("Не удалось разобрать страницу Spotify")?;
    let json: Value = serde_json::from_str(&after[..end]).map_err(|e| format!("JSON Spotify: {e}"))?;
    let entity = json
        .pointer("/props/pageProps/state/data/entity")
        .ok_or("В ответе Spotify нет данных плейлиста или альбома")?;
    let name = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("Импорт из Spotify")
        .trim()
        .to_string();
    let mut tracks = Vec::new();
    if let Some(list) = entity.get("trackList").and_then(Value::as_array) {
        for item in list {
            let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
            let artist = item.get("subtitle").and_then(Value::as_str).unwrap_or("").trim();
            if !title.is_empty() {
                tracks.push(SpotifyEntry {
                    artist: artist.replace('\u{00a0}', " "),
                    title: title.replace('\u{00a0}', " "),
                });
            }
        }
    } else if entity.get("type").and_then(Value::as_str) == Some("track") {
        let title = entity.get("title").or_else(|| entity.get("name")).and_then(Value::as_str).unwrap_or("").trim();
        let artist = entity
            .get("artists")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.get("name").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        if !title.is_empty() {
            tracks.push(SpotifyEntry { artist, title: title.to_string() });
        }
    }
    if tracks.is_empty() {
        return Err("В этой ссылке не нашлось треков (возможно, плейлист приватный)".into());
    }
    Ok((name, tracks))
}

#[derive(Clone, Debug)]
pub struct ImportResult {
    pub playlist: Playlist,
    pub total: usize,
    pub matched: usize,
    pub missed: Vec<String>,
}

/// Ищет треки в Яндекс Музыке, создаёт новый плейлист в аккаунте пользователя и добавляет совпадения.
pub fn import_to_yandex(
    api: &Api,
    uid: &str,
    playlist_title: &str,
    entries: &[SpotifyEntry],
    mut on_progress: impl FnMut(usize, usize, &str),
) -> Res<ImportResult> {
    if uid.trim().is_empty() {
        return Err("Сначала войдите в аккаунт Яндекс Музыки".into());
    }
    if entries.is_empty() {
        return Err("Список треков пуст".into());
    }
    let mut matched: Vec<Track> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut missed: Vec<String> = Vec::new();
    let total = entries.len();
    for (idx, entry) in entries.iter().enumerate() {
        let query = entry.query();
        on_progress(idx + 1, total, &query);
        match api.search(&query, "track") {
            Ok(res) => {
                if let Some(track) = res.tracks.into_iter().find(|t| !t.is_nonmusic()) {
                    if seen.insert(track.id.clone()) {
                        matched.push(track);
                    }
                } else {
                    missed.push(query);
                }
            }
            Err(_) => missed.push(query),
        }
    }
    if matched.is_empty() {
        return Err("Ни один трек не найден в Яндекс Музыке".into());
    }
    let title = if playlist_title.trim().is_empty() { "Импорт из Spotify" } else { playlist_title.trim() };
    let playlist = api.create_playlist(uid, title)?;
    for chunk in matched.chunks(50) {
        api.add_to_playlist(uid, &playlist.kind, chunk)?;
    }
    Ok(ImportResult {
        playlist,
        total,
        matched: matched.len(),
        missed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotify_urls_and_uris() {
        assert_eq!(
            parse_spotify_target("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc"),
            Some((SpotifyKind::Playlist, "37i9dQZF1DXcBWIGoYBM5M".into()))
        );
        assert_eq!(
            parse_spotify_target("https://open.spotify.com/intl-ru/album/4aawyAB9vmqN3uQ7FjRGTy"),
            Some((SpotifyKind::Album, "4aawyAB9vmqN3uQ7FjRGTy".into()))
        );
        assert_eq!(
            parse_spotify_target("spotify:track:4uLU6hMCjMI75M1A2tKUQC"),
            Some((SpotifyKind::Track, "4uLU6hMCjMI75M1A2tKUQC".into()))
        );
        assert_eq!(parse_spotify_target("https://example.com/playlist/123"), None);
    }

    #[test]
    fn parses_plain_text_track_lists() {
        let parsed = parse_text_tracks("1. Radiohead — Creep\nDaft Punk - One More Time\n\n# comment\nSingle Query");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0], SpotifyEntry { artist: "Radiohead".into(), title: "Creep".into() });
        assert_eq!(parsed[1], SpotifyEntry { artist: "Daft Punk".into(), title: "One More Time".into() });
        assert_eq!(parsed[2], SpotifyEntry { artist: "".into(), title: "Single Query".into() });
    }

    #[test]
    fn extracts_tracks_from_embed_html() {
        let sample = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"My Mix","trackList":[{"title":"Song A","subtitle":"Artist A"},{"title":"Song B","subtitle":"Artist B"}]}}}}}}</script></html>"#;
        let (name, tracks) = parse_embed_html(sample).unwrap();
        assert_eq!(name, "My Mix");
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].query(), "Artist A Song A");
    }
}

// ---------------------------------------------------------------------------
// OAuth 2.0 Authorization Code + PKCE (публичный клиент, без client_secret)
// ---------------------------------------------------------------------------

pub const SPOTIFY_REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
pub const SPOTIFY_SCOPES: &str =
    "user-library-read playlist-read-private playlist-read-collaborative user-top-read user-read-recently-played";

#[derive(Clone, Debug)]
pub struct PkceSession {
    pub client_id: String,
    pub verifier: String,
    pub state: String,
    pub auth_url: String,
}

fn base64url_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < data.len() {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        }
        if i + 2 < data.len() {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        }
        i += 3;
    }
    out
}

fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
        0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
        0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
        0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19,
    ];
    let bit_len = (msg.len() as u64) * 8;
    let mut data = msg.to_vec();
    data.push(0x80);
    while (data.len() % 64) != 56 { data.push(0); }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]);
        }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h = [
            h[0].wrapping_add(a), h[1].wrapping_add(b), h[2].wrapping_add(c), h[3].wrapping_add(d),
            h[4].wrapping_add(e), h[5].wrapping_add(f), h[6].wrapping_add(g), h[7].wrapping_add(hh),
        ];
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i*4..i*4+4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn rand_url_safe(len: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut bytes = Vec::with_capacity(len);
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for i in 0..len {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(seed ^ ((i as u128).wrapping_mul(0x9e3779b97f4a7c15)));
        h.write_u32(std::process::id());
        let val = h.finish();
        seed = seed.rotate_left(7) ^ (val as u128);
        bytes.push((val & 0xff) as u8);
    }
    base64url_encode(&bytes)
}

pub fn create_pkce_session(client_id: &str) -> Res<PkceSession> {
    let cid = client_id.trim();
    if cid.len() < 16 || !cid.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Укажите корректный Spotify Client ID (латиница и цифры).".into());
    }
    let verifier = rand_url_safe(48);
    let challenge = base64url_encode(&sha256(verifier.as_bytes()));
    let state = rand_url_safe(16);
    let auth_url = reqwest::Url::parse_with_params(
        "https://accounts.spotify.com/authorize",
        &[
            ("response_type", "code"),
            ("client_id", cid),
            ("scope", SPOTIFY_SCOPES),
            ("redirect_uri", SPOTIFY_REDIRECT_URI),
            ("state", state.as_str()),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
        ],
    )
    .map_err(|e| format!("URL авторизации: {e}"))?
    .to_string();
    Ok(PkceSession { client_id: cid.to_string(), verifier, state, auth_url })
}

/// Извлекает `?code=` из callback URL или возвращает сам код, если вставлен напрямую.
pub fn parse_callback_code(raw: &str, expected_state: Option<&str>) -> Res<String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Пустой код или callback URL.".into());
    }
    if s.starts_with("http://") || s.starts_with("https://") || s.contains("code=") {
        let normalized = if s.starts_with("http") { s.to_string() } else { format!("http://127.0.0.1/?{s}") };
        let url = reqwest::Url::parse(&normalized).map_err(|e| format!("Некорректный callback URL: {e}"))?;
        let mut code = None;
        let mut state = None;
        let mut err = None;
        for (k, v) in url.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => err = Some(v.into_owned()),
                _ => {}
            }
        }
        if let Some(e) = err {
            return Err(format!("Spotify отклонил вход: {e}"));
        }
        if let (Some(exp), Some(got)) = (expected_state, state.as_deref()) {
            if exp != got {
                return Err("Не совпал state в ответе Spotify.".into());
            }
        }
        return code.ok_or_else(|| "В callback URL не найден параметр code.".into());
    }
    Ok(s.to_string())
}

/// Слушает локальный `127.0.0.1:8888/callback` на ПК до 180 секунд.
#[cfg(not(target_os = "android"))]
pub fn wait_for_local_callback(expected_state: &str) -> Res<String> {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:8888")
        .map_err(|e| format!("Порт 8888 занят ({e}). Вставьте callback URL вручную."))?;
    listener.set_nonblocking(true).ok();
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    while std::time::Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                if !path.starts_with("/callback") {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }
                let full_url = format!("http://127.0.0.1:8888{path}");
                let parsed = parse_callback_code(&full_url, Some(expected_state));
                let body = if parsed.is_ok() {
                    "<html><body style='font-family:sans-serif;text-align:center;padding:48px'><h2>Spotify подключён!</h2><p>Можно закрыть эту вкладку и вернуться в Волну.</p></body></html>"
                } else {
                    "<html><body style='font-family:sans-serif;text-align:center;padding:48px'><h2>Ошибка входа</h2><p>Вернитесь в Волну и попробуйте ещё раз.</p></body></html>"
                };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
                return parsed;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => return Err(format!("Ошибка ожидания входа: {e}")),
        }
    }
    Err("Время ожидания входа в Spotify истекло.".into())
}

pub fn exchange_pkce_code(pkce: &PkceSession, code: &str) -> Res<String> {
    let client = Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| format!("http: {e}"))?;
    let resp = client
        .post("https://accounts.spotify.com/api/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", SPOTIFY_REDIRECT_URI),
            ("client_id", pkce.client_id.as_str()),
            ("code_verifier", pkce.verifier.as_str()),
        ])
        .send()
        .map_err(|e| format!("Spotify token: {e}"))?;
    let text = resp.text().map_err(|e| format!("ответ token: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("JSON token: {e}"))?;
    if let Some(tok) = v.get("access_token").and_then(Value::as_str) {
        return Ok(tok.to_string());
    }
    let err = v.get("error_description").or_else(|| v.get("error")).and_then(Value::as_str).unwrap_or("неизвестная ошибка");
    Err(format!("Spotify не выдал токен: {err}"))
}

fn spotify_get(client: &Client, token: &str, url: &str) -> Res<Value> {
    let resp = client
        .get(url)
        .bearer_auth(token)
        .send()
        .map_err(|e| format!("Spotify API: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Spotify API HTTP {}", resp.status()));
    }
    resp.json::<Value>().map_err(|e| format!("Spotify JSON: {e}"))
}

fn extract_sp_track(item: &Value) -> Option<SpotifyEntry> {
    let title = item.get("name").and_then(Value::as_str)?.trim();
    if title.is_empty() { return None; }
    let artist = item
        .get("artists")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    Some(SpotifyEntry { artist, title: title.to_string() })
}

#[derive(Clone, Debug, Default)]
pub struct AccountSyncSummary {
    pub liked_added: usize,
    pub playlists_created: usize,
    pub tracks_added: usize,
}

/// Полное сканирование аккаунта Spotify:
/// - «Любимые треки» → лайки в Яндекс Музыке
/// - Все плейлисты, «Недавно играло» и «Топ треков» (миксы/радио) → отдельные плейлисты
pub fn sync_spotify_account(
    api: &Api,
    uid: &str,
    access_token: &str,
    mut on_status: impl FnMut(i32, &str),
) -> Res<AccountSyncSummary> {
    if uid.trim().is_empty() {
        return Err("Сначала войдите в аккаунт Яндекс Музыки".into());
    }
    let client = Client::builder().timeout(Duration::from_secs(20)).build().map_err(|e| format!("http: {e}"))?;
    let mut summary = AccountSyncSummary::default();

    // 1. Любимые треки → в «Мне нравится».
    on_status(10, "Сканируем любимые треки Spotify…");
    let mut liked_entries = Vec::new();
    let mut next_url = Some("https://api.spotify.com/v1/me/tracks?limit=50".to_string());
    let mut pages = 0;
    while let Some(url) = next_url.take() {
        if pages >= 6 { break; }
        pages += 1;
        if let Ok(v) = spotify_get(&client, access_token, &url) {
            if let Some(items) = v.get("items").and_then(Value::as_array) {
                for row in items {
                    if let Some(e) = row.get("track").and_then(extract_sp_track) {
                        liked_entries.push(e);
                    }
                }
            }
            next_url = v.get("next").and_then(Value::as_str).map(String::from);
        }
    }
    if !liked_entries.is_empty() {
        let mut matched_ids = Vec::new();
        let mut seen = HashSet::new();
        for (i, entry) in liked_entries.iter().enumerate() {
            on_status(10 + ((i * 25) / liked_entries.len().max(1)) as i32, &format!("Лайки {}/{}: {}", i + 1, liked_entries.len(), entry.title));
            if let Ok(res) = api.search(&entry.query(), "track") {
                if let Some(t) = res.tracks.into_iter().find(|t| !t.is_nonmusic()) {
                    if seen.insert(t.id.clone()) {
                        let full = match &t.album_id {
                            Some(a) if !a.is_empty() => format!("{}:{a}", t.id),
                            _ => t.id.clone(),
                        };
                        matched_ids.push(full);
                    }
                }
            }
        }
        for chunk in matched_ids.chunks(50) {
            let csv = chunk.join(",");
            if api.like(uid, &csv, false).is_ok() {
                summary.liked_added += chunk.len();
            }
        }
    }

    // 2. Все плейлисты пользователя.
    on_status(40, "Сканируем плейлисты Spotify…");
    let mut playlists: Vec<(String, String)> = Vec::new();
    let mut next_pl = Some("https://api.spotify.com/v1/me/playlists?limit=50".to_string());
    let mut pl_pages = 0;
    while let Some(url) = next_pl.take() {
        if pl_pages >= 4 { break; }
        pl_pages += 1;
        if let Ok(v) = spotify_get(&client, access_token, &url) {
            if let Some(items) = v.get("items").and_then(Value::as_array) {
                for p in items {
                    if let (Some(id), Some(name)) = (p.get("id").and_then(Value::as_str), p.get("name").and_then(Value::as_str)) {
                        playlists.push((id.to_string(), name.trim().to_string()));
                    }
                }
            }
            next_pl = v.get("next").and_then(Value::as_str).map(String::from);
        }
    }
    let pl_count = playlists.len().max(1);
    for (pi, (pl_id, pl_name)) in playlists.iter().enumerate() {
        on_status(40 + ((pi * 40) / pl_count) as i32, &format!("Плейлист {}/{}: {pl_name}", pi + 1, playlists.len()));
        let mut entries = Vec::new();
        let mut next_tr = Some(format!("https://api.spotify.com/v1/playlists/{pl_id}/tracks?limit=50"));
        let mut tr_pages = 0;
        while let Some(url) = next_tr.take() {
            if tr_pages >= 4 { break; }
            tr_pages += 1;
            if let Ok(v) = spotify_get(&client, access_token, &url) {
                if let Some(items) = v.get("items").and_then(Value::as_array) {
                    for row in items {
                        if let Some(e) = row.get("track").and_then(extract_sp_track) {
                            entries.push(e);
                        }
                    }
                }
                next_tr = v.get("next").and_then(Value::as_str).map(String::from);
            }
        }
        if entries.is_empty() { continue; }
        let title = if pl_name.is_empty() { "Spotify плейлист".to_string() } else { format!("Spotify · {pl_name}") };
        if let Ok(res) = import_to_yandex(api, uid, &title, &entries, |_, _, _| {}) {
            summary.playlists_created += 1;
            summary.tracks_added += res.matched;
        }
    }

    // 3. Радио / недавно прослушанное и топ треков → отдельные плейлисты.
    for (pct, label, url) in [
        (85, "Spotify · Недавно играло", "https://api.spotify.com/v1/me/player/recently-played?limit=50"),
        (93, "Spotify · Топ треков", "https://api.spotify.com/v1/me/top/tracks?limit=50&time_range=short_term"),
    ] {
        on_status(pct, &format!("Создаём микс «{label}»…"));
        if let Ok(v) = spotify_get(&client, access_token, url) {
            let mut entries = Vec::new();
            if let Some(items) = v.get("items").and_then(Value::as_array) {
                for row in items {
                    let obj = row.get("track").unwrap_or(row);
                    if let Some(e) = extract_sp_track(obj) {
                        entries.push(e);
                    }
                }
            }
            if !entries.is_empty() {
                if let Ok(res) = import_to_yandex(api, uid, label, &entries, |_, _, _| {}) {
                    summary.playlists_created += 1;
                    summary.tracks_added += res.matched;
                }
            }
        }
    }

    on_status(100, "Синхронизация Spotify завершена!");
    Ok(summary)
}
