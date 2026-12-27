//! Bounded wallpaper file decoder with revision identity; independent of Android/JNI.
use std::io::{Cursor, Read};
use std::path::Path;
use std::os::unix::fs::MetadataExt;

const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_DIM: u32 = 1441;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct Revision { inode: u64, size: u64, modified_secs: i64, modified_nanos: i64 }
pub(super) fn revision(p:&Path) -> Option<Revision> {
    let m=std::fs::symlink_metadata(p).ok()?;
    if !m.is_file() || m.len()==0 || m.len()>MAX_BYTES {return None;}
    Some(Revision{inode:m.ino(),size:m.len(),modified_secs:m.mtime(),modified_nanos:m.mtime_nsec()})
}

/// The Java output is a bounded JPEG. Validate again without caching by filename,
/// so choosing a replacement always changes the texture on the next resume.
pub(super) fn decode(p:&Path, expected:Revision) -> Option<(Vec<u8>,u32,u32)> {
    if revision(p)? != expected { return None; }
    let mut bytes=Vec::with_capacity(expected.size as usize);
    std::fs::File::open(p).ok()?.take(MAX_BYTES+1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != expected.size || revision(p)? != expected {return None;}
    let mut reader=image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(MAX_DIM);
    limits.max_image_height=Some(MAX_DIM);
    limits.max_alloc=Some(32*1024*1024);
    reader.limits(limits);
    let img=reader.decode().ok()?.to_rgba8();
    let (w,h)=(img.width(),img.height());
    if w==0 || h==0 || w>MAX_DIM || h>MAX_DIM {return None;}
    Some((img.into_raw(),w,h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
    static NEXT:AtomicU64=AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let id=NEXT.fetch_add(1,Ordering::Relaxed);
            let p=std::env::temp_dir().join(format!("volna-wallpaper-test-{}-{id}",std::process::id()));
            fs::create_dir(&p).unwrap();Self(p)
        }
        fn file(&self)->PathBuf {self.0.join("wallpaper.jpg")}
    }
    impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn jpeg(p:&Path,w:u32,h:u32){
        let img=image::RgbImage::from_pixel(w,h,image::Rgb([49,126,180]));
        image::codecs::jpeg::JpegEncoder::new_with_quality(fs::File::create(p).unwrap(),90)
            .encode_image(&img).unwrap();
    }
    #[test] fn valid_image_decodes_within_bound(){
        let t=Temp::new();let p=t.file();jpeg(&p,321,123);
        let (rgba,w,h)=decode(&p,revision(&p).unwrap()).unwrap();assert_eq!((w,h),(321,123));
        assert_eq!(rgba.len(),321*123*4);assert_eq!(rgba[3],255);
    }
    #[test] fn excessive_dimensions_rejected(){
        let t=Temp::new();let p=t.file();jpeg(&p,MAX_DIM+1,8);
        assert!(decode(&p,revision(&p).unwrap()).is_none());
    }
    #[test] fn oversized_file_rejected_before_decode(){
        let t=Temp::new();let p=t.file();fs::File::create(&p).unwrap().set_len(MAX_BYTES+1).unwrap();
        assert!(revision(&p).is_none());
    }
    #[test] fn malformed_file_rejected(){
        let t=Temp::new();let p=t.file();fs::write(&p,b"not a jpeg").unwrap();
        assert!(decode(&p,revision(&p).unwrap()).is_none());
    }
    #[test] fn stale_revision_rejected(){
        let t=Temp::new();let p=t.file();jpeg(&p,5,5);let old=revision(&p).unwrap();
        let mut bytes=fs::read(&p).unwrap();bytes.extend_from_slice(b"new image");fs::write(&p,bytes).unwrap();
        assert!(decode(&p,old).is_none());
    }
    #[test] fn symlink_rejected(){
        let t=Temp::new();let p=t.file();let other=t.0.join("other.jpg");jpeg(&other,5,5);
        std::os::unix::fs::symlink(&other,&p).unwrap();assert!(revision(&p).is_none());
    }
}
