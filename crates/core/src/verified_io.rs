//! Size-bounded stream verification; no filesystem or network dependency in this logic.
use sha2::{Digest,Sha256};
use std::io::{Read,Write};

#[cfg(test)]
pub fn copy_verified(input:impl Read, output:impl Write, expected_size:u64, digest:&str)->Result<(),String>{
    copy_progress(input,output,expected_size,digest, |_| {})
}
pub fn copy_progress(mut input:impl Read, mut output:impl Write, expected_size:u64, digest:&str,mut progress:impl FnMut(u64))->Result<(),String>{
    let mut total=0u64; let mut sha=Sha256::new(); let mut buf=[0u8;65536];
    loop {
        // Read at most one byte past the declared size to reject oversize.
        let limit=expected_size.saturating_sub(total).saturating_add(1).min(buf.len() as u64) as usize;
        let n=input.read(&mut buf[..limit]).map_err(|_|"Не удалось прочитать пакет".to_string())?;
        if n==0{break;}
        total=total.checked_add(n as u64).ok_or("Недопустимый размер файла")?;
        if total>expected_size{return Err("Размер пакета превышает размер релиза".into());}
        sha.update(&buf[..n]);output.write_all(&buf[..n]).map_err(|_|"Не удалось сохранить пакет".to_string())?;
        progress(total);
    }
    if total!=expected_size{return Err("Пакет скачан не полностью".into());}
    let actual=format!("{:x}",sha.finalize());
    if !actual.eq_ignore_ascii_case(digest){return Err("SHA-256 пакета не совпадает с GitHub".into());}
    output.flush().map_err(|_|"Не удалось сохранить пакет".to_string())?;
    Ok(())
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn reports_bytes_written(){
        let bytes=vec![7u8;170000];
        let sha=format!("{:x}",Sha256::digest(&bytes));
        let mut positions=Vec::new();
        copy_progress(&bytes[..],Vec::new(),bytes.len() as u64,&sha,|n|positions.push(n)).unwrap();
        assert_eq!(positions,[65536,131072,170000]);
    }
    #[test]fn correct_truncated_oversize_and_wrong_hash(){
        let bytes=b"synthetic release fixture, not an executable";
        let sha=format!("{:x}",Sha256::digest(bytes));
        let mut out=Vec::new();
        assert!(copy_verified(&bytes[..],&mut out,bytes.len() as u64,&sha).is_ok());
        assert_eq!(&out,bytes);
        assert!(copy_verified(&bytes[..bytes.len()-1],Vec::new(),bytes.len() as u64,&sha).is_err());
        assert!(copy_verified(&bytes[..],Vec::new(),bytes.len() as u64-1,&sha).is_err());
        assert!(copy_verified(&bytes[..],Vec::new(),bytes.len() as u64,&"0".repeat(64)).is_err());
    }
    #[test]fn handles_multiple_chunks(){
        let bytes=vec![42u8;180_000]; let sha=format!("{:x}",Sha256::digest(&bytes));
        let mut out=Vec::new();
        assert!(copy_verified(&bytes[..],&mut out,bytes.len() as u64,&sha).is_ok());assert_eq!(out,bytes);
    }
}
