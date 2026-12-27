//! Device-local continuation. Only catalog IDs are saved, never media URLs or tokens.
use super::{Api, Engine, Instant, Repeat, Source};
use super::super::wave_session::Resume;
use crate::config;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    ids: Vec<String>,
    source: Source,
    position: f32,
    repeat: Repeat,
    shuffle: bool,
}

fn path(uid: &str) -> Option<PathBuf> {
    if uid.is_empty() || uid.len() > 64 || !uid.bytes().all(|c| c.is_ascii_digit()) { return None; }
    Some(config::dir().join(format!("playback-{uid}.json")))
}

impl Engine {
    pub(super) fn checkpoint(&mut self, force: bool) {
        if !self.loaded || self.uid.is_empty() { return; }
        let Some(current) = &self.q.current else { return };
        let pos = self.pos();
        if !pos.is_finite() || pos < 0.0 { return; }
        if let Some((generation, paused, previous, at)) = self.checkpoint {
            if !force && generation == self.gen && paused == self.paused
                && (previous == pos || (!paused && at.elapsed().as_secs() < 4 && (previous-pos).abs() < 5.0)) {
                return;
            }
        }
        self.checkpoint = Some((self.gen,self.paused,pos,Instant::now()));
        let Some(file) = path(&self.uid) else { return };
        let mut ids = vec![current.id.clone()];
        if !self.q.is_wave() {
            ids.extend(self.q.queue.iter().take(100).map(|t|t.id.clone()));
        }
        let saved = Saved { ids, source:self.q.source.clone(), position:pos,
                            repeat:self.q.repeat, shuffle:self.q.shuffle };
        if let Ok(bytes) = serde_json::to_vec(&saved) {
            let tmp = file.with_extension(format!("{}.tmp",std::process::id()));
            if std::fs::create_dir_all(config::dir()).and_then(|_|config::write_private(&tmp,&bytes))
                .and_then(|_|std::fs::rename(&tmp,&file)).is_err() {
                config::log("Не удалось сохранить позицию воспроизведения");
            }
        }
    }
}

pub(super) fn restore(api: &Api, uid: &str) -> Option<Resume> {
    let file = path(uid)?;
    if file.metadata().ok()?.len() > 65536 { return None; }
    let saved: Saved = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    if saved.ids.len()>101 || !saved.position.is_finite() || saved.position<0.0 { return None; }
    let first = saved.ids.first()?;
    let found: HashMap<_,_> = api.tracks(&saved.ids).ok()?.into_iter().map(|t|(t.id.clone(),t)).collect();
    let current = found.get(first)?;
    if current.explicit && !crate::api::allow_explicit() { return None; }
    let position = if saved.position*1000.0 >= current.duration_ms as f32 { 0.0 } else { saved.position };
    let tracks: Vec<_> = saved.ids.iter().filter_map(|id|found.get(id).cloned()).collect();
    let order = (saved.shuffle && matches!(saved.source, Source::List { .. })).then(||(0..tracks.len()).collect());
    Some(Resume { source:saved.source, tracks, index:0, position, repeat:saved.repeat, order })
}
