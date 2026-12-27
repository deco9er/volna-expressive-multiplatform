//! Volna Flow: independent continuous satin ribbon, not a dot/particle field.
//! No audio acquisition, I/O, GLSL runtime or external imagery. A smooth RMS
//! envelope supplied by the existing player only changes width and curvature.
//! The path is sampled analytically, without random points or a frequency claim.

const MAX_EDGE: usize = 768;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile { width:usize, height:usize }
impl Profile {
    /// Preserve the physical aspect, never allocate by an unbounded window size.
    pub fn for_size(width:f32,height:f32)->Self {
        let w=safe_size(width); let h=safe_size(height);
        let long=w.max(h);
        let limit=if long<=700.0 {448.0} else if long<=1280.0 {640.0} else {MAX_EDGE as f32};
        let edge=long.min(limit);
        Self {
            width:((w/long*edge).round() as usize).clamp(1,MAX_EDGE),
            height:((h/long*edge).round() as usize).clamp(1,MAX_EDGE),
        }
    }
    pub fn width(self)->usize {self.width}
    pub fn height(self)->usize {self.height}
    pub fn rgba_bytes(self)->usize {self.width*self.height*4}
}
fn finite(v:f32,fallback:f32)->f32 {if v.is_finite(){v}else{fallback}}
fn safe_size(v:f32)->f32 { finite(v,1.0).clamp(1.0,65_536.0) }
fn smooth(v:f32)->f32 {let t=v.clamp(0.0,1.0);t*t*(3.0-2.0*t)}
fn lobe(v:f32,radius:f32)->f32 {smooth(1.0-v.abs()/radius.max(0.0001))}

/// The connected ribbon bends along the longer screen axis. Cross-sections
/// form a single broad fold with two continuous fine outer contours. Each row
/// (column in landscape) has bounded precomputed geometry, no per-pixel trig.
#[derive(Clone,Copy,Default)]
struct Section {center:f32,width:f32,bend:f32}
impl Section {
    fn at(u:f32,t:f32,level:f32)->Self {
        let motion=t.sin();
        Self {
            center:0.40*(3.10*u+0.20+0.40*motion).sin()
                +0.11*(6.0*u+0.20*motion).sin()
                +0.035*level*(2.0*u+t).sin(),
            width:0.255+0.090*(2.5*u-0.50*motion).cos()+0.090*level,
            bend:(3.1*u+0.60*motion).sin(),
        }
    }
    fn ink(self,v:f32,aa:f32)->f32 {
        let q=(v-self.center)/self.width;
        let a=q.abs();
        let aa=(aa/self.width).min(1.0);
        // Fast transparent region. Every visible feature follows the same
        // smooth connected curve; there are no random speckles or scatter.
        if a>1.30+aa {return 0.0;}
        let cover=smooth((1.0+aa-a)/(2.0*aa.max(0.0001)));
        let broad=lobe(q-0.48*self.bend,0.65);
        let rim=smooth((a-0.80)/0.19);
        let fold=lobe(q-(0.34*self.bend+0.29),0.065+aa);
        let low=lobe(q-(0.25*self.bend-0.39),0.095+aa);
        let side=0.76+0.24*(1.0+q*self.bend).clamp(0.0,2.0);
        let face=(0.055+0.235*broad+0.24*rim*side+0.15*fold+0.073*low)*cover;
        let contour=0.105*lobe(a-1.20,0.041+aa);
        (face+contour).min(0.48)
    }
}

pub struct Flow {
    profile:Profile,
    sections:Vec<Section>,
}
impl Flow {
    pub fn new(profile:Profile)->Self {
        Self {profile,sections:vec![Section::default();profile.width.max(profile.height)]}
    }
    /// Writes caller-owned RGBA. No allocation, audio, random input or network
    /// during the render. Focus coordinates are normalized screen positions.
    pub fn render(&mut self,phase:f32,level:f32,ink:[u8;3],light:bool,mask:f32,
                  logical_w:f32,logical_h:f32,focus_x:f32,focus_y:f32,out:&mut[u8])->bool {
        let p=self.profile;
        if out.len()!=p.rgba_bytes(){return false;}
        let t=finite(phase,0.0).rem_euclid(std::f32::consts::TAU);
        let level=finite(level,0.0).clamp(0.0,1.0);
        let wide=p.width>p.height;
        let (long,short)=if wide{(p.width,p.height)}else{(p.height,p.width)};
        for (i,s) in self.sections.iter_mut().take(long).enumerate() {
            *s=Section::at(2.0*(i as f32+0.5)/long as f32-1.0,t,level);
        }
        let aa=1.6/short as f32;
        let mask=finite(mask,0.0).clamp(0.0,1.0);
        let fx=finite(focus_x,0.5).clamp(0.0,1.0);
        let fy=finite(focus_y,0.5).clamp(0.0,1.0);
        // Quiet negative space around title/transport; independent of texture
        // scale. Keep the mark readable even on ultrawide/tall windows.
        let rx=(224.0/safe_size(logical_w)).clamp(0.10,0.72);
        let ry=(174.0/safe_size(logical_h)).clamp(0.10,0.65);
        let contrast=if light{0.90}else{1.0};
        let w_inv=1.0/p.width as f32;
        let h_inv=1.0/p.height as f32;
        for (y,row) in out.chunks_exact_mut(p.width*4).enumerate() {
            let y01=(y as f32+0.5)*h_inv;
            let v_y=1.0-2.0*y01;
            let m_y=((y01-fy)/ry).powi(2);
            for (x,pixel) in row.chunks_exact_mut(4).enumerate() {
                let x01=(x as f32+0.5)*w_inv;
                let section=if wide{self.sections[x]}else{self.sections[y]};
                let v=if wide{v_y}else{2.0*x01-1.0};
                let mut a=section.ink(v,aa);
                if mask>0.0 && a>0.0 {
                    let m_x=((x01-fx)/rx).powi(2);
                    // No new whole-window mask/image layer required.
                    let space=0.24+0.76*smooth(m_x+m_y);
                    a*=1.0-mask*(1.0-space);
                }
                let alpha=(255.0*a*contrast).round() as u8;
                pixel.copy_from_slice(&[ink[0],ink[1],ink[2],alpha]);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn image(w:f32,h:f32,t:f32,l:f32,mask:f32,fx:f32,fy:f32,light:bool)->(Profile,Vec<u8>) {
        let p=Profile::for_size(w,h); let mut f=Flow::new(p); let mut b=vec![0;p.rgba_bytes()];
        let ink=if light{[23;3]}else{[245;3]};
        assert!(f.render(t,l,ink,light,mask,w,h,fx,fy,&mut b));(p,b)
    }
    #[test] fn aspect_and_budget() {
        for (w,h) in [(360.,800.),(390.,844.),(844.,390.),(1024.,768.),(1440.,900.),(1920.,1080.),(2560.,1440.)] {
            let p=Profile::for_size(w,h); assert!(p.width.max(p.height)<=MAX_EDGE);
            assert!(p.rgba_bytes()<=MAX_EDGE*MAX_EDGE*4);
            assert!((p.width as f32/p.height as f32 - w/h).abs()<0.008);
        }
        for (w,h) in [(f32::MAX,f32::MAX),(1.,f32::MAX),(0.,0.),(f32::NAN,f32::INFINITY),(-1.,500.)] {
            let p=Profile::for_size(w,h); assert!(p.width>0&&p.height>0&&p.rgba_bytes()<=MAX_EDGE*MAX_EDGE*4);
        }
    }
    #[test] fn finite_reproducible_monochrome() {
        let (p,a)=image(390.,844.,0.,0.,0.,0.5,0.5,false);
        let (_,b)=image(390.,844.,f32::NAN,f32::INFINITY,f32::NAN,f32::NAN,f32::NAN,false);
        assert_eq!(a,b); assert_eq!(p.rgba_bytes(),a.len());
        assert!(a.chunks_exact(4).all(|p|p[..3]==[245;3]));
        let (_,l)=image(390.,844.,0.,0.,0.,0.5,0.5,true);
        assert!(l.chunks_exact(4).all(|p|p[..3]==[23;3]));
        let mut f=Flow::new(p); assert!(!f.render(0.,0.,[0;3],false,0.,390.,844.,0.5,0.5,&mut[0;16]));
    }
    #[test] fn connected_sweep_no_speckles() {
        for (w,h) in [(390.,844.),(844.,390.),(1440.,900.)] {
            let (p,a)=image(w,h,0.8,0.4,0.,0.5,0.5,false);
            let wide=p.width>p.height;let (n,m)=if wide{(p.width,p.height)}else{(p.height,p.width)};
            // Every long-axis cross-section has a continuous strong central
            // band. At most three visible intervals (body+two fine contours).
            for i in 0..n {
                let mut run=false; let mut spans=0;let mut max_run=0;let mut len=0;
                for j in 0..m {
                    let (x,y)=if wide{(i,j)}else{(j,i)};
                    if a[(y*p.width+x)*4+3]>8 {
                        if !run{spans+=1;len=0;run=true;} len+=1;max_run=max_run.max(len);
                    }else{run=false;}
                }
                assert!((1..=3).contains(&spans) && max_run>m/12,"{w}x{h}: {i} {spans} {max_run}");
            }
        }
    }
    #[test] fn envelope_and_continuous_phase() {
        let (_,a)=image(390.,844.,0.6,0.,0.,0.5,0.5,false);
        let (_,b)=image(390.,844.,0.6,1.,0.,0.5,0.5,false);
        let (_,c)=image(390.,844.,0.62,0.,0.,0.5,0.5,false);
        let area=|buf:&[u8]|buf.chunks_exact(4).filter(|p|p[3]>8).count();
        assert!(area(&b)>area(&a)*11/10);assert_ne!(a,c);
        let mad=a.chunks_exact(4).zip(c.chunks_exact(4)).map(|(a,c)|a[3].abs_diff(c[3]) as u64).sum::<u64>() as f64/(a.len()/4) as f64;
        assert!(mad<3.0,"phase discontinuity {mad}");
        let (_,z)=image(390.,844.,0.,0.,0.,0.5,0.5,false);
        let (_,period)=image(390.,844.,std::f32::consts::TAU,0.,0.,0.5,0.5,false);
        assert_eq!(z,period);
    }
    #[test] fn local_focus_attenuation() {
        let (p,a)=image(390.,844.,0.8,0.6,0.,0.5,0.5,false);
        let (_,b)=image(390.,844.,0.8,0.6,1.,0.5,0.5,false);
        let mut central=(0u64,0u64); let mut unchanged=0;
        for (i,(a,b)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
            let x=(i%p.width) as f32/p.width as f32;
            let y=(i/p.width) as f32/p.height as f32;
            assert!(b[3]<=a[3]);
            if (x-0.5).abs()<0.20 && (y-0.5).abs()<0.10 {central.0+=a[3] as u64;central.1+=b[3] as u64;}
            if (y-0.5).abs()>0.30 && a[3]>8 && a==b{unchanged+=1;}
        }
        assert!(central.1<central.0*3/4&&central.0>0&&unchanged>0);
    }
}
