//! Verify a detached release signature before replacing this portable EXE.
use std::{fs,io::{Read,Write},path::Path};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use sha2::{Sha256,Digest};
use ring::signature::{UnparsedPublicKey,RSA_PKCS1_2048_8192_SHA256};

pub fn verify(version:&str,digest:&str,encoded:&str) -> bool {
    let Ok(bytes)=STANDARD.decode(encoded) else {return false};
    let message=format!("Volna-Expensive.exe\n{version}\n{digest}");
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256,include_bytes!("../signing/update-public.der"))
        .verify(message.as_bytes(),&bytes).is_ok()
}

pub fn install(download:&Path, version:&str, digest:&str, signature:&str) -> Result<(),String> {
    if !verify(version,digest,signature) {return Err("Подпись выпуска не совпадает. Установка отменена.".into());}
    let exe=std::env::current_exe().map_err(|e|e.to_string())?;
    let staging=exe.with_extension(format!("{}.pending",std::process::id()));
    let old=exe.with_extension(format!("{}.previous",std::process::id()));
    if old.exists() {return Err("Резервный файл уже существует. Перезапустите приложение.".into());}
    let mut input=fs::File::open(download).map_err(|e|e.to_string())?;
    let mut temp=fs::OpenOptions::new().create_new(true).write(true).open(&staging)
        .map_err(|_|"Нет доступа к папке приложения. Перенесите EXE в доступную для записи папку.")?;
    let result=(||->Result<(),String>{
        let mut hash=Sha256::new();
        let mut buf=[0;65536];
        loop {
            let n=input.read(&mut buf).map_err(|e|e.to_string())?;
            if n==0 {break}
            hash.update(&buf[..n]);temp.write_all(&buf[..n]).map_err(|e|e.to_string())?;
        }
        temp.sync_all().map_err(|e|e.to_string())?;
        drop(temp);
        if format!("{:x}",hash.finalize())!=digest {return Err("Файл изменился после загрузки.".into());}
        fs::rename(&exe,&old).map_err(|_|"Не удалось заменить приложение. Закройте другие копии Волны.")?;
        let rollback=||{
            if fs::rename(&old,&exe).is_err(){return "Не удалось восстановить EXE. Старая версия сохранена в файле .previous.";}
            "Обновление не установлено. Предыдущая версия восстановлена."
        };
        if fs::rename(&staging,&exe).is_err(){return Err(rollback().into());}
        if std::process::Command::new(&exe).spawn().is_err(){return Err(rollback().into());}
        Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(staging);}
    result
}
