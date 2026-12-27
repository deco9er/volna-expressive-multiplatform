//! Check public GitHub metadata and the downloaded Windows binary without installing it.
#[path="../upgrade.rs"]
#[allow(dead_code)]
mod upgrade;
use yamusic_core::update::{check,AppInfo,REPOSITORY,download_progress};
fn main() {
    let dir=std::env::temp_dir().join("volna-release-check");
    let app=AppInfo{name:"Volna-Expensive",version:"1.2.24",repository:REPOSITORY};
    let release=check(app).unwrap().expect("expected newer release");
    let asset=release.asset.unwrap();
    assert!(upgrade::verify(&release.version,asset.sha256(),&release.signature));
    assert!(!upgrade::verify("0.0.0",asset.sha256(),&release.signature));
    let mut previous=0;
    let path=download_progress(&asset,&dir,|n| {assert!(n>previous);previous=n;}).unwrap();
    assert_eq!(previous,asset.size());
    assert!(!release.notes.contains("windows-rsa-sha256"));
    println!("Verified {} {} bytes",release.version,previous);
    std::fs::remove_file(path).unwrap();
    assert!(check(AppInfo{version:&release.version,..app}).unwrap().is_none());
}
