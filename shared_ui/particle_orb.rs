//! Slint binding for the fluid ribbon. Compatibility names preserve the saved
//! preference and existing native entry points. No decoder or audio worker.
use slint::{Color,Image,Rgba8Pixel,SharedPixelBuffer};
use std::cell::RefCell;
use super::OrbPainter;
#[path="orb_math.rs"] mod orb_math;
use orb_math::{Flow,Profile};

#[derive(Default)]
pub(super) struct Painter { kernel:Option<(Profile,Flow)> }

impl Painter {
    pub(super) fn render(&mut self,phase:f32,level:f32,ink:Color,light:bool,mask:f32,
                         width:f32,height:f32,focus_x:f32,focus_y:f32)->Image {
        // Lazy, bounded rectangular buffer, only rebuild geometry scratch when
        // the size class/aspect changes. No texture-sized retained audio data.
        let profile=Profile::for_size(width,height);
        if self.kernel.as_ref().map(|(p,_)|*p)!=Some(profile) {
            self.kernel=Some((profile,Flow::new(profile)));
        }
        let (_,flow)=self.kernel.as_mut().expect("bounded ribbon initialized");
        let mut buf=SharedPixelBuffer::<Rgba8Pixel>::new(profile.width() as u32,profile.height() as u32);
        flow.render(phase,level,[ink.red(),ink.green(),ink.blue()],light,mask,width,height,focus_x,focus_y,buf.make_mut_bytes());
        Image::from_rgba8(buf)
    }
}

pub(super) fn bind(api:OrbPainter<'_>) {
    let painter=RefCell::new(Painter::default());
    api.on_render(move |phase,level,ink:Color,light,mask,width,height,focus_x,focus_y| {
        painter.borrow_mut().render(phase,level,ink,light,mask,width,height,focus_x,focus_y)
    });
    api.set_ready(true);
}
