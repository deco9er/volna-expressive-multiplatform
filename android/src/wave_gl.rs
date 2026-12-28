//! Native animated themes, using real Paper Shaders GLSL (Apache-2.0).
//! The root window is rendered after Skia's clear; the native shader is drawn
//! into a low-resolution cached FBO, then blitted before interactive Slint UI.
//! No external media, mood palette or audio capture. The provided RMS only
//! adds a subtle pulse to the existing shader.
use glow::HasContext;
use slint::Color;
use std::{collections::HashMap,time::{Duration,Instant}};

const FRAME_INTERVAL:Duration=Duration::from_millis(48);
const VERTEX:&str="#version 300 es\nprecision mediump float;\nin vec2 a_position;\nout vec2 v_uv;\nvoid main(){v_uv=a_position*0.5+0.5;gl_Position=vec4(a_position,0.0,1.0);}";
const BLIT:&str="#version 300 es\nprecision mediump float;\nin vec2 v_uv;\nuniform sampler2D u_tex;\nout vec4 fragColor;\nvoid main(){fragColor=texture(u_tex,v_uv);}";

#[derive(Clone,Copy,PartialEq)]
pub enum Motion { Still, Moving }
struct Target { fbo:glow::Framebuffer, tex:glow::Texture, width:i32, height:i32 }
struct Saved {
    program:u32,array_buffer:u32,framebuffer:u32,texture:u32,active_texture:i32,
    vao:Option<u32>,sampler:Option<u32>,viewport:[i32;4],
    blend:bool,scissor:bool,depth:bool,stencil:bool,cull:bool,
}
#[derive(Clone,Copy)]
struct Preset {
    style:i32, scale:f32, radius:f32, angle:f32, distortion:f32, swirl:f32,
    size:f32, spread:f32, density:f32, stroke:f32, taper:f32, softness:f32,
    noise:f32, shape:f32, frequency:f32, amplitude:f32, spacing:f32, proportion:f32,
    intensity:f32,
}
// One independently chosen geometry and motion preset for each stable UI ID.
const PRESETS:[Preset;14]=[
    // Lilac: volumetric dot orb.
    Preset{style:0,scale:15.,radius:0.86,angle:0.12,distortion:0.0,swirl:0.0,size:0.55,spread:0.70,density:0.4,stroke:0.12,taper:0.0,softness:0.035,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.54},
    // Blueberry: tapered spiral.
    Preset{style:1,scale:1.28,radius:0.9,angle:0.52,distortion:0.16,swirl:0.2,size:0.5,spread:0.5,density:0.64,stroke:0.24,taper:0.32,softness:0.03,noise:0.10,shape:1.,frequency:0.7,amplitude:0.7,spacing:0.9,proportion:0.2,intensity:0.33},
    // Quartz: moving mesh spots softly mixed into the theme surface.
    Preset{style:2,scale:1.12,radius:0.9,angle:-0.55,distortion:0.36,swirl:0.35,size:0.62,spread:0.4,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.60},
    // Forest: fine diagonally drifting, sine-like wave lines.
    Preset{style:3,scale:0.76,radius:0.9,angle:0.65,distortion:0.0,swirl:0.0,size:0.5,spread:0.5,density:0.4,stroke:0.12,taper:0.1,softness:0.045,noise:0.0,shape:2.5,frequency:0.35,amplitude:0.45,spacing:0.38,proportion:0.12,intensity:0.24},
    // Ocean: broad flowing irregular waves.
    Preset{style:3,scale:0.60,radius:0.9,angle:-0.25,distortion:0.0,swirl:0.0,size:0.5,spread:0.5,density:0.4,stroke:0.12,taper:0.1,softness:0.08,noise:0.0,shape:1.5,frequency:0.55,amplitude:0.58,spacing:0.70,proportion:0.25,intensity:0.22},
    // Amber: broad spiral rings.
    Preset{style:1,scale:1.52,radius:0.9,angle:-0.28,distortion:0.34,swirl:0.0,size:0.5,spread:0.5,density:0.88,stroke:0.30,taper:0.12,softness:0.07,noise:0.18,shape:1.,frequency:0.6,amplitude:0.6,spacing:0.9,proportion:0.2,intensity:0.25},
    // Graphite: larger, quiet monochrome particles.
    Preset{style:0,scale:11.,radius:1.03,angle:-0.42,distortion:0.0,swirl:0.0,size:0.40,spread:0.24,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.45},
    // MD3 Light: restrained soft mesh in light tones.
    Preset{style:2,scale:0.79,radius:0.9,angle:0.33,distortion:0.10,swirl:0.21,size:0.5,spread:0.5,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.42},
    // Glass: mesh + fine particle orb, sampled through frosted layers.
    Preset{style:4,scale:12.,radius:0.85,angle:0.04,distortion:0.17,swirl:0.14,size:0.52,spread:0.32,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.55},
    // Ink: neutral spiral, slender broad strokes.
    Preset{style:1,scale:1.85,radius:0.9,angle:0.7,distortion:0.07,swirl:0.0,size:0.5,spread:0.5,density:0.91,stroke:0.12,taper:0.48,softness:0.025,noise:0.04,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.27},
    // Paper: neutral open lines and a light surface.
    Preset{style:3,scale:0.88,radius:0.9,angle:-0.52,distortion:0.0,swirl:0.0,size:0.5,spread:0.5,density:0.4,stroke:0.12,taper:0.1,softness:0.025,noise:0.0,shape:1.,frequency:0.29,amplitude:0.28,spacing:0.36,proportion:0.10,intensity:0.18},
    // Actual system Monet palette, rotating dot-orbit.
    Preset{style:0,scale:19.,radius:0.97,angle:0.6,distortion:0.0,swirl:0.0,size:0.75,spread:0.48,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.37},
    // Actual system Monet palette, softly tapered flowing rings.
    Preset{style:1,scale:1.04,radius:0.9,angle:-0.65,distortion:0.27,swirl:0.0,size:0.5,spread:0.5,density:0.78,stroke:0.25,taper:0.37,softness:0.11,noise:0.13,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.16},
    // MD3 Dark (UI ID 14; ID 13 is a separate vector planet): subdued moving tonal mesh.
    Preset{style:2,scale:0.93,radius:0.9,angle:-0.18,distortion:0.22,swirl:0.27,size:0.5,spread:0.5,density:0.4,stroke:0.12,taper:0.1,softness:0.04,noise:0.0,shape:1.,frequency:0.6,amplitude:1.,spacing:1.,proportion:0.2,intensity:0.24},
];
fn rgb(c:Color)->[f32;3]{[c.red(),c.green(),c.blue()].map(|v|v as f32/255.)}
fn mix(a:[f32;3],b:[f32;3],k:f32)->[f32;3]{std::array::from_fn(|i|a[i]*(1.-k)+b[i]*k)}
fn rgba(rgb:[f32;3],alpha:f32)->[f32;4]{[rgb[0],rgb[1],rgb[2],alpha]}
type CacheKey=(i32,i32,i32,[u8;9]);
pub struct Wave {
    gl:glow::Context,wave:glow::Program,blit:glow::Program,
    blit_tex:Option<glow::UniformLocation>,quad:glow::Buffer,vao:Option<glow::VertexArray>,
    noise:glow::Texture,target:Option<Target>,
    uniforms:HashMap<&'static str,Option<glow::UniformLocation>>,
    time:f32,last_tick:Option<Instant>,last_frame:Option<Instant>,cache:Option<CacheKey>,
}
impl Wave {
    pub unsafe fn new(gl:glow::Context,fragment:&str)->Result<Self,String>{
        // All actual GLSL uses ES 3.0 core derivatives; unsupported contexts
        // fail cleanly and the Slint scene falls back to its bundled artwork.
        if gl.version().major < 3 {return Err("Требуется OpenGL ES 3 для фона".into());}
        let wave=program(&gl,VERTEX,fragment)?;
        let blit=match program(&gl,VERTEX,BLIT){Ok(p)=>p,Err(e)=>{gl.delete_program(wave);return Err(e)}};
        let quad=gl.create_buffer()?;
        let saved=gl.get_parameter_i32(glow::ARRAY_BUFFER_BINDING);
        gl.bind_buffer(glow::ARRAY_BUFFER,Some(quad));
        let verts:[f32;8]=[-1.,-1.,1.,-1.,-1.,1.,1.,1.];
        let bytes:Vec<u8>=verts.iter().flat_map(|x|x.to_ne_bytes()).collect();
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER,&bytes,glow::STATIC_DRAW);
        gl.bind_buffer(glow::ARRAY_BUFFER,native(saved).map(glow::NativeBuffer));
        let vao=Some(gl.create_vertex_array()?);
        let noise=make_noise(&gl)?;
        let names=["u_time","u_level","u_style","u_resolution","u_scale","u_radius","u_angle","u_noiseTexture","u_colorBack","u_colorFront","u_colors[0]","u_colorsCount","u_stepsPerColor","u_size","u_sizeRange","u_spreading","u_distortion","u_swirl","u_grainMixer","u_grainOverlay","u_density","u_strokeWidth","u_strokeCap","u_strokeTaper","u_noise","u_noiseFrequency","u_softness","u_shape","u_frequency","u_amplitude","u_spacing","u_proportion"];
        let uniforms=names.into_iter().map(|n|(n,gl.get_uniform_location(wave,n))).collect();
        let blit_tex=gl.get_uniform_location(blit,"u_tex");
        Ok(Self{gl,wave,blit,blit_tex,quad,vao,noise,target:None,uniforms,time:0.,last_tick:None,last_frame:None,cache:None})
    }
    // Source API compatibility only. No original mood colors can reach the renderer.
    pub fn set_mood(&mut self,_mood:Option<yamusic_core::api::Mood>)->bool{false}
    pub fn animating(&self)->bool{false}
    pub unsafe fn draw(&mut self,width:u32,height:u32,motion:Motion,theme:i32,surface:Color,ink:Color,fg:Color,level:f32){
        if width==0||height==0{return}
        let now=Instant::now();
        if motion==Motion::Moving {
            if let Some(last)=self.last_tick {self.time=(self.time+now.duration_since(last).as_secs_f32().min(0.12)*0.38)%10000.;}
            self.last_tick=Some(now);
        } else {self.last_tick=None;}
        let long=width.max(height) as f32;
        // Never allocate a texture based on arbitrary screen dimensions.
        let scale=(1.0_f32/3.0).min(640.0/long);
        let (tw,th)=((width as f32*scale).round().max(1.) as i32,(height as f32*scale).round().max(1.) as i32);
        // ID 13 uses the independent vector planet. ID 14 selects the appended preset.
        let id=match theme {14=>13,_=>theme.clamp(0,12)};
        let key=(tw,th,id,[surface.red(),surface.green(),surface.blue(),ink.red(),ink.green(),ink.blue(),fg.red(),fg.green(),fg.blue()]);
        let saved=self.save();
        let gl=&self.gl;
        if self.target.as_ref().is_none_or(|t|t.width!=tw||t.height!=th){
            if let Some(old)=self.target.take(){gl.delete_framebuffer(old.fbo);gl.delete_texture(old.tex);}
            self.target=make_target(gl,tw,th).ok();
            self.cache=None;
        }
        let Some(target)=&self.target else {self.restore(&saved);return};
        gl.disable(glow::BLEND);gl.disable(glow::SCISSOR_TEST);gl.disable(glow::DEPTH_TEST);gl.disable(glow::STENCIL_TEST);gl.disable(glow::CULL_FACE);
        if let Some(vao)=self.vao{gl.bind_vertex_array(Some(vao));}
        gl.bind_buffer(glow::ARRAY_BUFFER,Some(self.quad));gl.enable_vertex_attrib_array(0);gl.vertex_attrib_pointer_f32(0,2,glow::FLOAT,false,0,0);
        let recompute=self.cache!=Some(key)||(motion==Motion::Moving&&self.last_frame.is_none_or(|t|now.duration_since(t)>=FRAME_INTERVAL));
        if recompute {
            let p=PRESETS[id as usize];
            let base=rgb(surface); let primary=rgb(ink); let text=rgb(fg);
            let ink=mix(primary,text,0.25);
            let front=rgba(ink,p.intensity);
            let mut colors=[0f32;40];
            // Mesh positions use opaque tonal roles; dot cells use varying
            // alpha over the same base. Never use Yandex mood/music colors.
            let mesh=p.style==2||p.style==4;
            for (i,c) in colors.chunks_exact_mut(4).enumerate(){
                let k=[0.14,0.42,0.68,0.26,0.56,0.11,0.45,0.28,0.62,0.18][i]*p.intensity;
                let v=if mesh{rgba(mix(base,if i%3==0{text}else{primary},k),1.)}else{rgba(ink,(k+0.10).min(0.76))};
                c.copy_from_slice(&v);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER,Some(target.fbo));gl.viewport(0,0,tw,th);gl.use_program(Some(self.wave));
            let u=|n:&str|self.uniforms.get(n).and_then(|x|x.as_ref());
            let set=|n:&str,v:f32|gl.uniform_1_f32(u(n),v);
            let level=if level.is_finite(){level.clamp(0.,1.)}else{0.};
            gl.uniform_1_i32(u("u_style"),p.style);gl.uniform_2_f32(u("u_resolution"),tw as f32,th as f32);
            gl.uniform_4_f32_slice(u("u_colorBack"),&rgba(base,1.));gl.uniform_4_f32_slice(u("u_colorFront"),&front);
            gl.uniform_4_f32_slice(u("u_colors[0]"),&colors);set("u_colorsCount",5.);
            for (n,v) in [
                ("u_time",self.time),("u_level",level),("u_scale",p.scale),("u_radius",p.radius),("u_angle",p.angle),
                ("u_stepsPerColor",2.),("u_size",p.size*(1.+0.13*level)),("u_sizeRange",0.14),("u_spreading",p.spread),
                ("u_distortion",p.distortion+level*0.045),("u_swirl",p.swirl),("u_grainMixer",0.),("u_grainOverlay",0.),
                ("u_density",p.density),("u_strokeWidth",p.stroke),("u_strokeCap",0.),("u_strokeTaper",p.taper),
                ("u_noise",p.noise),("u_noiseFrequency",0.35),("u_softness",p.softness),("u_shape",p.shape),
                ("u_frequency",p.frequency),("u_amplitude",p.amplitude+level*0.10),("u_spacing",p.spacing),("u_proportion",p.proportion)
            ]{set(n,v);}
            gl.active_texture(glow::TEXTURE0);gl.bind_sampler(0,None);gl.bind_texture(glow::TEXTURE_2D,Some(self.noise));
            gl.uniform_1_i32(u("u_noiseTexture"),0);gl.draw_arrays(glow::TRIANGLE_STRIP,0,4);
            self.cache=Some(key);self.last_frame=Some(now);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER,native(saved.framebuffer as i32).map(glow::NativeFramebuffer));
        gl.viewport(0,0,width as i32,height as i32);gl.use_program(Some(self.blit));gl.active_texture(glow::TEXTURE0);gl.bind_sampler(0,None);gl.bind_texture(glow::TEXTURE_2D,Some(target.tex));
        gl.uniform_1_i32(self.blit_tex.as_ref(),0);gl.draw_arrays(glow::TRIANGLE_STRIP,0,4);
        self.restore(&saved);
    }
    unsafe fn save(&self) -> Saved {
        let gl = &self.gl;
        let int = |p| gl.get_parameter_i32(p);
        let mut viewport = [0; 4];
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
        let es3 = self.vao.is_some();
        let active_texture = int(glow::ACTIVE_TEXTURE);
        gl.active_texture(glow::TEXTURE0);
        let saved = Saved {
            program: int(glow::CURRENT_PROGRAM) as u32,
            array_buffer: int(glow::ARRAY_BUFFER_BINDING) as u32,
            framebuffer: int(glow::FRAMEBUFFER_BINDING) as u32,
            texture: int(glow::TEXTURE_BINDING_2D) as u32,
            active_texture,
            vao: es3.then(|| int(glow::VERTEX_ARRAY_BINDING) as u32),
            sampler: es3.then(|| int(glow::SAMPLER_BINDING) as u32),
            viewport,
            blend: gl.is_enabled(glow::BLEND),
            scissor: gl.is_enabled(glow::SCISSOR_TEST),
            depth: gl.is_enabled(glow::DEPTH_TEST),
            stencil: gl.is_enabled(glow::STENCIL_TEST),
            cull: gl.is_enabled(glow::CULL_FACE),
        };
        gl.active_texture(active_texture as u32);
        saved
    }

    unsafe fn restore(&self, s: &Saved) {
        let gl = &self.gl;
        let flag = |cap, on: bool| if on { gl.enable(cap) } else { gl.disable(cap) };
        flag(glow::BLEND, s.blend);
        flag(glow::SCISSOR_TEST, s.scissor);
        flag(glow::DEPTH_TEST, s.depth);
        flag(glow::STENCIL_TEST, s.stencil);
        flag(glow::CULL_FACE, s.cull);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, native(s.texture as i32).map(glow::NativeTexture));
        if let Some(sampler) = s.sampler {
            gl.bind_sampler(0, native(sampler as i32).map(glow::NativeSampler));
        }
        gl.active_texture(s.active_texture as u32);
        if let Some(vao) = s.vao {
            gl.bind_vertex_array(native(vao as i32).map(glow::NativeVertexArray));
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, native(s.array_buffer as i32).map(glow::NativeBuffer));
        gl.use_program(native(s.program as i32).map(glow::NativeProgram));
        gl.bind_framebuffer(glow::FRAMEBUFFER, native(s.framebuffer as i32).map(glow::NativeFramebuffer));
        let [x, y, w, h] = s.viewport;
        gl.viewport(x, y, w, h);
    }
}

impl Drop for Wave {
    fn drop(&mut self){unsafe{
        if let Some(t)=self.target.take(){self.gl.delete_framebuffer(t.fbo);self.gl.delete_texture(t.tex)}
        if let Some(vao)=self.vao{self.gl.delete_vertex_array(vao)}
        self.gl.delete_texture(self.noise);self.gl.delete_buffer(self.quad);self.gl.delete_program(self.wave);self.gl.delete_program(self.blit);
    }}
}
unsafe fn make_noise(gl:&glow::Context)->Result<glow::Texture,String>{
    // Paper's randomR/randomGB helpers sample a 100x100 nearest-filtered
    // random texture. Stable bytes prevent scene flicker across restarts.
    let mut bytes=[0u8;100*100*4];let mut state=0x9e3779b9u32;
    for v in &mut bytes{state^=state<<13;state^=state>>17;state^=state<<5;*v=(state>>24) as u8;}
    let active=gl.get_parameter_i32(glow::ACTIVE_TEXTURE);
    gl.active_texture(glow::TEXTURE0);let saved=gl.get_parameter_i32(glow::TEXTURE_BINDING_2D);
    let tex=gl.create_texture()?;gl.bind_texture(glow::TEXTURE_2D,Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D,0,glow::RGBA as i32,100,100,0,glow::RGBA,glow::UNSIGNED_BYTE,glow::PixelUnpackData::Slice(Some(&bytes)));
    gl.tex_parameter_i32(glow::TEXTURE_2D,glow::TEXTURE_MIN_FILTER,glow::NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D,glow::TEXTURE_MAG_FILTER,glow::NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D,glow::TEXTURE_WRAP_S,glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D,glow::TEXTURE_WRAP_T,glow::REPEAT as i32);
    gl.bind_texture(glow::TEXTURE_2D,native(saved).map(glow::NativeTexture));gl.active_texture(active as u32);
    Ok(tex)
}
fn native(id: i32) -> Option<std::num::NonZeroU32> {
    std::num::NonZeroU32::new(id as u32)
}

unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    let p = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
        let s = gl.create_shader(kind)?;
        #[cfg(not(target_os = "android"))]
        let desktop;
        #[cfg(not(target_os = "android"))]
        let src = if !gl.version().is_embedded {
            desktop = src.replace("#version 300 es", "#version 330 core").replace("precision mediump float;", "").replace("precision highp float;", "");
            desktop.as_str()
        } else { src };
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            let log = gl.get_shader_info_log(s);
            gl.delete_shader(s);
            gl.delete_program(p);
            return Err(format!("шейдер не собрался: {log}"));
        }
        gl.attach_shader(p, s);
        shaders.push(s);
    }
    gl.bind_attrib_location(p, 0, "a_position");
    gl.link_program(p);
    for s in shaders {
        gl.detach_shader(p, s);
        gl.delete_shader(s);
    }
    if !gl.get_program_link_status(p) {
        let log = gl.get_program_info_log(p);
        gl.delete_program(p);
        return Err(format!("шейдер не слинковался: {log}"));
    }
    Ok(p)
}

unsafe fn make_target(gl: &glow::Context, width: i32, height: i32) -> Result<Target, String> {
    let tex = gl.create_texture()?;
    gl.active_texture(glow::TEXTURE0);
    let prev_tex = gl.get_parameter_i32(glow::TEXTURE_BINDING_2D);
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA as i32,
        width,
        height,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(None),
    );
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    gl.bind_texture(glow::TEXTURE_2D, native(prev_tex).map(glow::NativeTexture));
    let prev_fbo = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING);
    let fbo = gl.create_framebuffer()?;
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
    let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
    gl.bind_framebuffer(glow::FRAMEBUFFER, native(prev_fbo).map(glow::NativeFramebuffer));
    if !ok {
        gl.delete_framebuffer(fbo);
        gl.delete_texture(tex);
        return Err("framebuffer волны не собрался".into());
    }
    Ok(Target { fbo, tex, width, height })
}
