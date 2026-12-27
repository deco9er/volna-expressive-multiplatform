//! Local-only monthly artist totals. No audio, token, track history, or networking.
use crate::api::Track;
use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, HashSet}, fs, io::{self, Read, Write}, path::{Path, PathBuf}, sync::{Mutex, OnceLock}, time::{Duration, Instant}};

const MAX_ARTISTS: usize = 1024;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const SAVE_EVERY: Duration = Duration::from_secs(5);
const MAX_TICK: Duration = Duration::from_secs(3);
const MIN_SAMPLE: Duration = Duration::from_millis(100);
const MAX_MONTH_MS: u64 = 31 * 24 * 3600 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankEntry { pub id: String, pub name: String, pub seconds: u64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Artist { name: String, millis: u64 }
#[derive(Debug, Serialize, Deserialize)]
struct Disk { version: u8, month: String, artists: BTreeMap<String, Artist> }
impl Disk {
    fn new(month: &str) -> Self { Self { version: 1, month: month.into(), artists: BTreeMap::new() } }
    fn add(&mut self, artists: &[(String,String)], ms: u64) {
        if ms == 0 { return; }
        let mut seen = HashSet::new();
        for (id, name) in artists {
            if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) || name.is_empty() || name.len() > 512 || name.chars().any(char::is_control) || !seen.insert(id) { continue; }
            if self.artists.len() >= MAX_ARTISTS && !self.artists.contains_key(id) { continue; }
            let a = self.artists.entry(id.clone()).or_insert_with(|| Artist { name: name.clone(), millis: 0 });
            a.name.clone_from(name);
            a.millis = a.millis.saturating_add(ms).min(MAX_MONTH_MS);
        }
    }
    fn top(&self, limit: usize) -> Vec<RankEntry> {
        let mut rows: Vec<_> = self.artists.iter().filter(|(_,a)| a.millis >= 60_000).collect();
        rows.sort_by(|(ai,a),(bi,b)| b.millis.cmp(&a.millis).then_with(|| ai.cmp(bi)));
        rows.into_iter().take(limit).map(|(id,a)| RankEntry { id: id.clone(), name: a.name.clone(), seconds: a.millis / 1000 }).collect()
    }
}

/// The position is the real audio sink position, not optimistic UI seek position.
#[derive(Clone)]
struct Sample { generation: u64, seek: u64, position: f32, at: Instant, active: bool }
fn elapsed_ms(previous: &Sample, current: &Sample) -> u64 {
    if !(previous.active && current.active) || previous.generation != current.generation || previous.seek != current.seek { return 0; }
    let wall = current.at.saturating_duration_since(previous.at);
    if wall > MAX_TICK { return 0; } // suspend, stall, or a discontinuity
    let delta = current.position - previous.position;
    if !delta.is_finite() || delta <= 0.0 || delta > wall.as_secs_f32() + 0.18 { return 0; }
    // Do not count jumps, time paused, or time without sink progress beyond clock time.
    (1000.0 * delta.min(wall.as_secs_f32())).round() as u64
}

fn month() -> String { Local::now().format("%Y-%m").to_string() }
fn scope(uid: &str) -> String {
    // An opaque local filename, not a credential and never transmitted.
    format!("{:x}", Sha256::digest(format!("volna:artist-totals:v1:{uid}")))
}
fn read(path: &Path, month: &str) -> io::Result<Disk> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Disk::new(month)),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES { return Err(io::Error::other("local totals size")); }
    let d: Disk = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if d.version != 1 || d.artists.len() > MAX_ARTISTS || d.artists.iter().any(|(id,a)| id.is_empty() || id.len() > 128 || a.name.is_empty() || a.name.len() > 512 || a.millis > MAX_MONTH_MS) {
        return Err(io::Error::other("local totals format"));
    }
    Ok(d)
}
fn write(path: &Path, d: &Disk) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::other("local totals directory"))?;
    let mut dirs = fs::DirBuilder::new();
    dirs.recursive(true);
    #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; dirs.mode(0o700); }
    dirs.create(parent)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; opts.mode(0o600); }
    // A previous crash may leave this process-id scratch file. Never follow links.
    if tmp.exists() { fs::remove_file(&tmp)?; }
    let result = (|| {
        let mut file = opts.open(&tmp)?;
        let bytes = serde_json::to_vec(d).map_err(io::Error::other)?;
        if bytes.len() as u64 > MAX_BYTES { return Err(io::Error::other("local totals size")); }
        file.write_all(&bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        #[cfg(unix)] { let _ = fs::File::open(parent).and_then(|f| f.sync_all()); }
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result
}

struct Store {
    dir: PathBuf,
    profile: String,
    disk: Disk,
    previous: Option<Sample>,
    dirty: bool,
    readable: bool,
    saved: Instant,
}
impl Store {
    fn new(dir: PathBuf) -> Self { Self { dir, profile: String::new(), disk: Disk::new(""), previous: None, dirty: false, readable: true, saved: Instant::now() } }
    fn path(&self) -> PathBuf { self.dir.join(format!("{}.json",self.profile)) }
    fn flush(&mut self) -> io::Result<()> {
        if self.dirty && !self.profile.is_empty() && self.readable {
            write(&self.path(), &self.disk)?;
            self.dirty = false;
        }
        self.saved = Instant::now();
        Ok(())
    }
    fn select(&mut self, uid: &str, month: &str) -> bool {
        let profile = if uid.is_empty() { String::new() } else { scope(uid) };
        if self.profile != profile {
            // Avoid losing unsaved totals when a different account opens after an I/O failure.
            if self.flush().is_err() { self.previous = None; return false; }
            self.profile = profile;
            self.previous = None;
            self.dirty = false;
            self.readable = true;
            self.disk = Disk::new(month);
            if !self.profile.is_empty() {
                match read(&self.path(), month) {
                    Ok(d) => self.disk = d,
                    Err(_) => self.readable = false, // no silent overwrite of a damaged file
                }
            }
        }
        if self.disk.month != month {
            self.disk = Disk::new(month);
            self.previous = None;
            self.dirty = true;
            let _ = self.flush();
        }
        self.readable && !self.profile.is_empty()
    }
    fn observe(&mut self, uid: &str, month: &str, sample: Sample, artists: &[(String,String)]) {
        if !self.select(uid,month) { self.previous = None; return; }
        if self.previous.as_ref().is_some_and(|p| p.active == sample.active && p.generation == sample.generation && p.seek == sample.seek && sample.at.saturating_duration_since(p.at) < MIN_SAMPLE) { return; }
        let ms = self.previous.as_ref().map_or(0, |p| elapsed_ms(p,&sample));
        if ms > 0 && !artists.is_empty() { self.disk.add(artists,ms); self.dirty = true; }
        let stopped = self.previous.as_ref().is_some_and(|p| p.active && !sample.active);
        self.previous = Some(sample);
        if stopped || self.saved.elapsed() >= SAVE_EVERY { let _ = self.flush(); }
    }
    fn clear_temporaries(&self) -> io::Result<()> {
        let prefix = format!("{}.",self.profile);
        for entry in fs::read_dir(&self.dir)? {
            let entry=entry?;
            let name=entry.file_name();
            let name=name.to_string_lossy();
            if name.strip_prefix(&prefix).and_then(|n| n.strip_suffix(".tmp")).is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
    fn clear(&mut self, uid: &str, month: &str) -> io::Result<()> {
        // Explicit clear also repairs unreadable/corrupt local aggregates, never credentials.
        let _ = self.select(uid,month);
        if uid.is_empty() || self.profile != scope(uid) { return Err(io::Error::other("local totals account")); }
        let empty = Disk::new(month);
        write(&self.path(), &empty)?;
        self.disk = empty;
        self.dirty = false;
        self.readable = true;
        self.previous = None;
        self.saved = Instant::now();
        self.clear_temporaries()?;
        Ok(())
    }
}
fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Store::new(crate::config::dir().join("local-artist-totals"))))
}
pub fn top(uid: &str, limit: usize) -> Result<Vec<RankEntry>, ()> {
    if uid.is_empty() { return Ok(Vec::new()); }
    let mut s = store().lock().map_err(|_| ())?;
    if s.select(uid,&month()) { Ok(s.disk.top(limit.min(MAX_ARTISTS))) } else { Err(()) }
}
pub fn clear(uid: &str) -> bool {
    store().lock().is_ok_and(|mut s| s.clear(uid,&month()).is_ok())
}
pub(crate) fn flush() { if let Ok(mut s) = store().lock() { let _ = s.flush(); s.previous = None; } }
pub(crate) fn sample(uid: &str, track: Option<&Track>, generation: u64, seek: u64, position: f32, active: bool) {
    let music = track.filter(|t| !t.is_nonmusic());
    let artists: Vec<_> = music.into_iter().flat_map(|t| &t.artist_list).filter(|a| !a.various).map(|a| (a.id.clone(),a.name.clone())).collect();
    if let Ok(mut s) = store().lock() {
        s.observe(uid,&month(),Sample {generation,seek,position,at:Instant::now(),active: active && !artists.is_empty()}, &artists);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(at: Instant, p: f32, g: u64, seek: u64, active: bool) -> Sample { Sample {generation:g,seek,position:p,at,active} }
    fn tmp() -> PathBuf { std::env::temp_dir().join(format!("volna-local-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())) }
    #[test] fn only_sink_time_and_same_generation() {
        let a=Instant::now(); let b=a+Duration::from_secs(1); let p=sample(a,5.,1,1,true);
        assert_eq!(elapsed_ms(&p,&sample(b,6.,1,1,true)),1000);
        for n in [sample(b,120.,1,2,true),sample(b,120.,1,1,true),sample(b,4.,1,1,true),sample(b,6.,2,1,true),sample(b,6.,1,1,false),sample(b,5.,1,1,true),sample(a+Duration::from_secs(8),13.,1,1,true)] { assert_eq!(elapsed_ms(&p,&n),0); }
        assert_eq!(elapsed_ms(&sample(a,5.,1,1,false),&sample(b,6.,1,1,true)),0);
        assert_eq!(elapsed_ms(&p,&p),0);
    }
    #[test] fn totals_are_bounded_and_deduplicate() {
        let mut d=Disk::new("2040-01"); let a=vec![("synth-a".into(),"A".into()),("synth-a".into(),"A".into()),("synth-b".into(),"B".into())];
        d.add(&a,59999); assert!(d.top(5).is_empty()); d.add(&a,1);
        assert_eq!(d.top(5).iter().map(|r|r.seconds).collect::<Vec<_>>(),[60,60]);
        d.add(&a,u64::MAX); assert_eq!(d.top(5)[0].seconds,MAX_MONTH_MS/1000);
    }
    #[test] fn account_month_restart_and_clear() {
        let dir=tmp(); let mut s=Store::new(dir.clone()); let m="2040-01"; let a=vec![("synth-a".into(),"A".into())];
        assert!(s.select("test-profile-1",m)); s.disk.add(&a,90000); s.dirty=true; s.flush().unwrap();
        let path=s.path(); assert!(!path.to_string_lossy().contains("test-profile-1"));
        let raw=fs::read_to_string(&path).unwrap(); assert!(!raw.contains("test-profile-1"));
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; assert_eq!(fs::metadata(&path).unwrap().permissions().mode()&0o777,0o600); }
        let mut resumed=Store::new(dir.clone()); assert!(resumed.select("test-profile-1",m)); assert_eq!(resumed.disk.top(5)[0].seconds,90); assert!(resumed.previous.is_none());
        assert!(resumed.select("test-profile-2",m)); assert!(resumed.disk.top(5).is_empty());
        assert!(resumed.select("test-profile-1",m)); assert_eq!(resumed.disk.top(5)[0].seconds,90);
        assert!(resumed.select("test-profile-1","2040-02")); assert!(resumed.disk.top(5).is_empty());
        resumed.disk.add(&a,120000); resumed.dirty=true;
        let stale=resumed.path().with_extension("99999.tmp"); fs::write(&stale,b"synthetic old temp").unwrap();
        resumed.clear("test-profile-1","2040-02").unwrap(); assert!(resumed.disk.top(5).is_empty()); assert!(!stale.exists());
        let mut again=Store::new(dir.clone()); assert!(again.select("test-profile-1","2040-02")); assert!(again.disk.top(5).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn observe_actual_progress_pause_seek_clear_switch() {
        let dir=tmp(); let mut s=Store::new(dir.clone()); let m="2040-01";
        let a=vec![("synth-a".into(),"A".into())]; let b=vec![("synth-b".into(),"B".into())];
        let start=Instant::now(); let obs=|s:&mut Store, profile:&str, tick:u64, pos:f32, gen:u64, seek:u64, active:bool, names:&[(String,String)]| {
            s.observe(profile,m,sample(start+Duration::from_millis(tick*200),pos,gen,seek,active),names);
        };
        for n in 0..=300 {obs(&mut s,"profile-one",n,n as f32*0.2,1,1,true,&a);}
        let before=s.disk.artists["synth-a"].millis; assert!((59_500..=60_010).contains(&before));
        // Paused interval and huge position jump must not change the aggregate.
        obs(&mut s,"profile-one",301,60.,1,1,false,&a);
        obs(&mut s,"profile-one",351,60.,1,1,false,&a);
        obs(&mut s,"profile-one",352,240.,1,2,true,&a);
        assert_eq!(s.disk.artists["synth-a"].millis,before);
        for n in 353..=357 {obs(&mut s,"profile-one",n,240.+(n-352) as f32*0.2,1,2,true,&a);}
        assert!(s.disk.artists["synth-a"].millis > before+900);
        obs(&mut s,"profile-two",358,0.,2,2,true,&b);
        assert!(s.disk.artists.is_empty());
        obs(&mut s,"profile-two",359,0.2,2,2,true,&b);
        assert!(!s.disk.artists.contains_key("synth-a"));
        s.clear("profile-two",m).unwrap();
        obs(&mut s,"profile-two",360,0.4,2,2,true,&b);
        assert!(s.disk.artists.is_empty()); // no pre-clear sample can be re-counted
        assert!(s.select("profile-one",m)); assert!(s.disk.artists.contains_key("synth-a"));
        assert!(!s.select("",m)); assert!(s.disk.artists.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn corrupt_file_not_overwritten_without_clear() {
        let dir=tmp(); let mut s=Store::new(dir.clone()); let m="2040-01"; s.select("test-profile-1",m); fs::create_dir_all(&dir).unwrap(); fs::write(s.path(),b"invalid").unwrap();
        let mut retry=Store::new(dir.clone()); assert!(!retry.select("test-profile-1",m)); retry.flush().unwrap(); assert_eq!(fs::read(retry.path()).unwrap(),b"invalid");
        retry.clear("test-profile-1",m).unwrap(); assert!(retry.disk.top(5).is_empty()); fs::remove_dir_all(dir).unwrap();
    }
}
