/// Имя, которое Яндекс показывает в списке устройств аккаунта.
const APP_NAME: &str = "Волна · Expressive";

fn main() {
    println!("cargo:rustc-env=APP_NAME={APP_NAME}");
    let config=slint_build::CompilerConfiguration::new().embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("../android/ui/app.slint", config).unwrap();
    println!("cargo:rerun-if-changed=../icons/app.ico");
    let sdk=std::path::PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    if let Some(rc)=std::fs::read_dir(sdk).into_iter().flatten().flatten().map(|e|e.path().join("x64/rc.exe")).filter(|p|p.exists()).max(){
        let dir=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let res=dir.join("icon.res");
        let input=dir.join("icon.rc");
        std::fs::write(&input,"1 ICON \"../icons/app.ico\"\n").unwrap();
        if std::process::Command::new(rc).args(["/nologo","/fo"]).arg(&res).arg(input).status().unwrap().success(){
            println!("cargo:rustc-link-arg={}",res.display());
        }
    }
}
