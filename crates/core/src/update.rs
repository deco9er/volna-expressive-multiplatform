//! Volna-only update checker. No credentials; no executable replacement or install.
#[path="release_metadata.rs"] mod metadata;
#[path="check_gate.rs"] mod gate;
#[path="verified_io.rs"] mod verified_io;
#[path="update_download.rs"] mod update_download;
pub use update_download::{download_verified, download_progress};
pub use metadata::{Release, Asset, Platform, REPOSITORY, RELEASES};
pub use gate::Ticket;
pub static CHECKS:gate::Gate=gate::Gate::new();
// Unused by the actual Android target.
pub static ENABLED:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);

use std::sync::atomic::{AtomicU64,Ordering};
use std::time::{Duration,SystemTime,UNIX_EPOCH};
use std::io::Read;

pub const POLL: Duration=Duration::from_secs(6*3600);
static RETRY_AT:AtomicU64=AtomicU64::new(0);
const MAX_JSON:u64=4*1024*1024;

#[derive(Clone, Copy)]
pub struct AppInfo<'a>{pub name:&'a str,pub version:&'a str,pub repository:&'a str}

pub fn changes_url(_app:AppInfo<'_>,version:&str)->String{metadata::changes_url(version)}
pub fn http_client(app:AppInfo<'_>)->Result<reqwest::blocking::Client,String>{
    reqwest::blocking::Client::builder()
        .user_agent(format!("Volna-Expensive/{}",app.version))
        .https_only(true).redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).connect_timeout(Duration::from_secs(10))
        .build().map_err(|e|e.to_string())
}
fn unix_now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs()).unwrap_or(0)}
fn retry_at(headers:&reqwest::header::HeaderMap, now:u64)->Option<u64>{
    let num=|name:&str|headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok();
    let at=match num("retry-after"){
        Some(secs)=>now.saturating_add(secs),
        None if num("x-ratelimit-remaining")==Some(0)=>num("x-ratelimit-reset")?,
        None=>return None,
    };
    Some(at.max(now.saturating_add(60)))
}
fn limited(at:u64)->String{
    let time=i64::try_from(at).ok().and_then(|at|chrono::DateTime::from_timestamp(at,0))
        .map(|t|t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
    format!("GitHub ограничил запросы до {time}")
}
pub fn next_check()->Duration{
    POLL.max(Duration::from_secs(RETRY_AT.load(Ordering::Relaxed).saturating_sub(unix_now())))
}
pub fn check(app:AppInfo<'_>)->Result<Option<Release>,String>{
    let at=RETRY_AT.load(Ordering::Relaxed);
    if at>unix_now(){return Err(limited(at));}
    let resp=http_client(app)?.get(metadata::LATEST_API)
        .header("Accept","application/vnd.github+json")
        .send().map_err(|_|"Не удалось связаться с GitHub".to_string())?;
    if resp.status()==reqwest::StatusCode::NOT_FOUND{return Ok(None);}
    if !resp.status().is_success(){
        if let Some(at)=retry_at(resp.headers(),unix_now()).or_else(||(resp.status()==reqwest::StatusCode::TOO_MANY_REQUESTS).then(||unix_now().saturating_add(60))){
            RETRY_AT.store(at,Ordering::Relaxed);
            return Err(format!("{} (HTTP {})",limited(at),resp.status().as_u16()));
        }
        return Err(format!("GitHub: HTTP {}",resp.status().as_u16()))
    }
    if resp.content_length().is_some_and(|n|n>MAX_JSON){return Err("Ответ GitHub слишком большой".into());}
    let mut body=Vec::new();
    resp.take(MAX_JSON+1).read_to_end(&mut body).map_err(|_|"Ответ GitHub не прочитан".to_string())?;
    if body.len() as u64>MAX_JSON{return Err("Ответ GitHub слишком большой".into());}
    let v=serde_json::from_slice(&body).map_err(|_|"Некорректный ответ GitHub".to_string())?;
    metadata::parse_release(&v,app.version,metadata::platform()).map_err(str::to_string)
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn rate_limit(){
        let mut h=reqwest::header::HeaderMap::new();h.insert("retry-after","120".parse().unwrap());
        assert_eq!(retry_at(&h,1000),Some(1120));h.clear();
        h.insert("x-ratelimit-remaining","0".parse().unwrap());h.insert("x-ratelimit-reset","900".parse().unwrap());
        assert_eq!(retry_at(&h,1000),Some(1060));
    }
}
