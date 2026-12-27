//! Explicit, verified artifact download; creates files only in a dedicated app-owned directory.
//! It never unpacks, changes the installed package, runs commands or launches a process.
use super::Asset;
use std::fs::{File,OpenOptions,DirBuilder};
use std::path::{Path,PathBuf};
use std::sync::atomic::{AtomicU64,Ordering};
use std::time::{Duration,SystemTime,UNIX_EPOCH};

const CDN_HOSTS:&[&str]=&["release-assets.githubusercontent.com","objects.githubusercontent.com","github-releases.githubusercontent.com"];
fn allowed_redirect(url:&reqwest::Url)->bool{
    url.scheme()=="https" && url.port_or_known_default()==Some(443) && url.username().is_empty()
        && url.password().is_none() && url.fragment().is_none()
        && url.host_str().is_some_and(|h|CDN_HOSTS.contains(&h))
}
static NEXT:AtomicU64=AtomicU64::new(0);
struct Staging { dir:PathBuf, keep:bool }
impl Drop for Staging {
    fn drop(&mut self){
        if !self.keep {
            let _=std::fs::remove_file(self.dir.join("payload.part"));
            let _=std::fs::remove_dir(&self.dir);
        }
    }
}
fn staging(root:&Path)->Result<Staging,String>{
    std::fs::create_dir_all(root).map_err(|_|"Нет доступа к папке обновлений")?;
    let meta=std::fs::symlink_metadata(root).map_err(|_|"Нет доступа к папке обновлений")?;
    if !meta.is_dir() || meta.file_type().is_symlink(){return Err("Небезопасная папка обновлений".into());}
    let millis=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_millis()).unwrap_or(0);
    for _ in 0..8{
        let id=NEXT.fetch_add(1,Ordering::Relaxed);
        let dir=root.join(format!("download-{millis}-{}-{id}",std::process::id()));
        let mut builder=DirBuilder::new();
        #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; builder.mode(0o700); }
        match builder.create(&dir){
            Ok(())=>return Ok(Staging{dir,keep:false}),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(_)=>return Err("Не удалось создать папку загрузки".into()),
        }
    }
    Err("Не удалось создать уникальную папку загрузки".into())
}
fn fresh_file(path:&Path)->Result<File,String>{
    let mut options=OpenOptions::new();options.create_new(true).write(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt; options.mode(0o600);}
    options.open(path).map_err(|_|"Не удалось создать файл загрузки".into())
}

pub fn download_verified(asset:&Asset,root:&Path)->Result<PathBuf,String>{
    download_progress(asset, root, |_| {})
}

pub fn download_progress(asset:&Asset,root:&Path,progress:impl FnMut(u64))->Result<PathBuf,String>{
    // Asset has private fields and can be created only by the pinned release parser.
    let url=reqwest::Url::parse(asset.url()).map_err(|_|"Некорректная ссылка пакета")?;
    if url.scheme()!="https" || url.host_str()!=Some("github.com")
        || !url.path().starts_with("/deco9er/volna-expressive-multiplatform/releases/download/")
        || url.port_or_known_default()!=Some(443) || !url.username().is_empty()
        || url.password().is_some() || url.query().is_some() || url.fragment().is_some(){
        return Err("Некорректная ссылка пакета".into());
    }
    let client=reqwest::blocking::Client::builder().user_agent("Volna-Expensive/update-download")
        .https_only(true).gzip(false).timeout(Duration::from_secs(10*60)).connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(|attempt|{
            if attempt.previous().len()<5 && allowed_redirect(attempt.url()){attempt.follow()}
            else{attempt.error("untrusted redirect")}
        })).build().map_err(|_|"Не удалось подготовить загрузку")?;
    let resp=client.get(url).header("Accept-Encoding","identity").send().map_err(|_|"Не удалось скачать пакет с GitHub")?;
    if resp.status()!=reqwest::StatusCode::OK {return Err(format!("GitHub: HTTP {}",resp.status().as_u16()));}
    if resp.content_length().is_some_and(|len|len!=asset.size()){return Err("Размер пакета не совпадает с релизом".into());}
    let mut stage=staging(root)?;
    let part=stage.dir.join("payload.part"); let dest=stage.dir.join(asset.name());
    let mut file=fresh_file(&part)?;
    super::verified_io::copy_progress(resp,&mut file,asset.size(),asset.sha256(),progress)?;
    file.sync_all().map_err(|_|"Не удалось сохранить проверенный пакет")?;drop(file);
    std::fs::rename(&part,&dest).map_err(|_|"Не удалось завершить загрузку")?;
    stage.keep=true;Ok(dest)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn only_https_release_cdns(){
        for u in ["https://release-assets.githubusercontent.com/asset?temporary=1","https://objects.githubusercontent.com/github-production-release-asset/a"]{
            assert!(allowed_redirect(&reqwest::Url::parse(u).unwrap()))
        }
        for u in ["https://github.com/deco9er/other","https://release-assets.githubusercontent.com.evil.invalid/a",
            "http://objects.githubusercontent.com/a","https://a@objects.githubusercontent.com/a",
            "https://objects.githubusercontent.com:8443/a","https://objects.githubusercontent.com/a#other"] {
            assert!(!allowed_redirect(&reqwest::Url::parse(u).unwrap()),"{u}");
        }
    }
}
