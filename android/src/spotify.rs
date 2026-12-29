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
