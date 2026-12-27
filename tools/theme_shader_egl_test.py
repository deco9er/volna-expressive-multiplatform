#!/usr/bin/env python3
"""Offline GLES3 shader compile/link and render all 14 shader theme presets.
Uses Mesa surfaceless EGL; synthetic RMS only, no music/I/O besides output PNG.
"""
import ctypes as C, ctypes.util, re, sys, os, math
from pathlib import Path
os.environ.setdefault('EGL_PLATFORM','surfaceless')
os.environ.setdefault('LIBGL_ALWAYS_SOFTWARE','1')
E=C.CDLL('libEGL.so.1'); G=C.CDLL('libGLESv2.so.2')
I=C.c_int; U=C.c_uint; F=C.c_float; P=C.c_void_p
def bind(lib,name,result,*args):
    f=getattr(lib,name);f.restype=result;f.argtypes=args;return f
eget=bind(E,'eglGetDisplay',P,P); init=bind(E,'eglInitialize',U,P,C.POINTER(I),C.POINTER(I)); choose=bind(E,'eglChooseConfig',U,P,C.POINTER(I),C.POINTER(P),I,C.POINTER(I));api=bind(E,'eglBindAPI',U,U);surface=bind(E,'eglCreatePbufferSurface',P,P,P,C.POINTER(I));context=bind(E,'eglCreateContext',P,P,P,P,C.POINTER(I));current=bind(E,'eglMakeCurrent',U,P,P,P,P)
D=eget(None);major=I();minor=I();assert init(D,C.byref(major),C.byref(minor))
attrs=(I*13)(0x3033,1,0x3040,0x40,0x3024,8,0x3023,8,0x3022,8,0x3021,8,0x3038);conf=P();num=I()
assert choose(D,attrs,C.byref(conf),1,C.byref(num)) and num.value
assert api(0x30a0)
W,H=144,312
s=surface(D,conf,(I*5)(0x3057,W,0x3056,H,0x3038));ctx=context(D,conf,None,(I*3)(0x3098,3,0x3038));assert s and ctx and current(D,s,s,ctx)
def gl(n,ret,*args):return bind(G,'gl'+n,ret,*args)
shader=gl('CreateShader',U,U);source=gl('ShaderSource',None,U,I,C.POINTER(C.c_char_p),C.POINTER(I));compile=gl('CompileShader',None,U);get=gl('GetShaderiv',None,U,U,C.POINTER(I));slog=gl('GetShaderInfoLog',None,U,I,C.POINTER(I),C.c_char_p)
def sh(kind,src):
    h=shader(kind); ss=C.c_char_p(src.encode());source(h,1,C.byref(ss),None);compile(h);ok=I();get(h,0x8b81,C.byref(ok))
    if not ok.value:
        b=C.create_string_buffer(8192);slog(h,8192,None,b);raise RuntimeError(b.value.decode())
    return h
root=Path(__file__).resolve().parents[1]
v=sh(0x8b31,'#version 300 es\nvoid main(){float x=float((gl_VertexID & 1)*2-1);float y=float((gl_VertexID/2)*2-1);gl_Position=vec4(x,y,0.,1.);}')
f=sh(0x8b30,(root/'android/src/wave.frag').read_text())
p=gl('CreateProgram',U)();attach=gl('AttachShader',None,U,U);attach(p,v);attach(p,f);gl('LinkProgram',None,U)(p);ok=I();gl('GetProgramiv',None,U,U,C.POINTER(I))(p,0x8b82,C.byref(ok))
if not ok.value:
    b=C.create_string_buffer(8192);gl('GetProgramInfoLog',None,U,I,C.POINTER(I),C.c_char_p)(p,8192,None,b);raise RuntimeError(b.value.decode())
gl('UseProgram',None,U)(p);print('GLES3 compile/link PASS')
loc=gl('GetUniformLocation',I,U,C.c_char_p);u1=gl('Uniform1f',None,I,F);u1i=gl('Uniform1i',None,I,I);u2=gl('Uniform2f',None,I,F,F);u4=gl('Uniform4fv',None,I,I,C.POINTER(F))
def setf(n,v):u1(loc(p,n.encode()),float(v))
def seti(n,v):u1i(loc(p,n.encode()),int(v))
def set4(n,value):u4(loc(p,n.encode()),len(value)//4,(F*len(value))(*value))
u2(loc(p,b'u_resolution'),W,H)
tex=U();gl('GenTextures',None,I,C.POINTER(U))(1,C.byref(tex));gl('BindTexture',None,U,U)(0xde1,tex);tp=gl('TexParameteri',None,U,U,I)
for n in (0x2800,0x2801):tp(0xde1,n,0x2600)
for n in (0x2802,0x2803):tp(0xde1,n,0x2901)
state=0x9e3779b9;noise=[]
for _ in range(40000):
    state^=(state<<13)&0xffffffff;state^=state>>17;state^=(state<<5)&0xffffffff;state&=0xffffffff;noise.append(state>>24)
data=(C.c_ubyte*len(noise))(*noise);gl('TexImage2D',None,U,I,I,I,I,I,U,U,P)(0xde1,0,0x1908,100,100,0,0x1908,0x1401,C.cast(data,P));seti('u_noiseTexture',0)
gl('Viewport',None,I,I,I,I)(0,0,W,H)
draw=gl('DrawArrays',None,U,I,I); read=gl('ReadPixels',None,I,I,I,I,U,U,P)
pixels=(C.c_ubyte*(W*H*4))(); geterr=gl('GetError',U)
presets=[]
for line in (root/'android/src/wave_gl.rs').read_text().splitlines():
    if 'Preset{style:' in line:
        d={k:float(v) for k,v in re.findall(r'(\w+):(-?[\d.]+)',line)};presets.append(d)
assert len(presets)==14
palette=(root/'ui/expressive/palette.slint').read_text()
def colors(role):return re.findall(r'#[0-9a-f]{6}',re.search(r'out property <color> '+role+r':.*?\[([^;]+)\]\[min',palette).group(1))
surfs=colors('surface');inks=colors('primary');fgs=colors('fg')
def md3(role):
    return re.search(r'out property <color> '+role+r': md3-dark \? (#[0-9a-f]{6})',palette).group(1)
surfs+=['#11131b','#f9f8ff',md3('surface')];inks+=['#bac4ff','#45558f',md3('primary')];fgs+=['#e4e6f4','#181b25',md3('fg')]
def rgb(c):return [int(c[i:i+2],16)/255 for i in [1,3,5]]
def mix(a,b,k):return [x*(1-k)+y*k for x,y in zip(a,b)]
def setup(idx):
    p0=presets[idx];base=rgb(surfs[idx]);primary=rgb(inks[idx]);text=rgb(fgs[idx]);ink=mix(primary,text,.25);strength=p0['intensity']
    seti('u_style',p0['style']);set4('u_colorBack',base+[1]);set4('u_colorFront',ink+[strength])
    cc=[]
    for i,k in enumerate([.14,.42,.68,.26,.56,.11,.45,.28,.62,.18]):
        k*=strength
        cc+=mix(base,text if i%3==0 else primary,k)+[1] if p0['style'] in (2,4) else ink+[min(.76,k+.10)]
    set4('u_colors[0]',cc);setf('u_colorsCount',5)
    keys={'scale':'scale','radius':'radius','angle':'angle','size':'size','spread':'spreading','density':'density','stroke':'strokeWidth','taper':'strokeTaper','noise':'noise','shape':'shape','frequency':'frequency','amplitude':'amplitude','spacing':'spacing','proportion':'proportion','swirl':'swirl','distortion':'distortion','softness':'softness'}
    for k,n in keys.items():setf('u_'+n,p0[k])
    for n,val in [('stepsPerColor',2),('sizeRange',.14),('grainMixer',0),('grainOverlay',0),('strokeCap',0),('noiseFrequency',.35)]:setf('u_'+n,val)
def frame(t,l):
    setf('u_time',t);setf('u_level',l);draw(5,0,4);read(0,0,W,H,0x1908,0x1401,C.cast(pixels,P));assert not geterr()
    return bytes(pixels)
imgs=[]; names=['Lilac','Blueberry','Quartz','Forest','Ocean','Amber','Graphite','MD3 Light','Glass','Ink','Paper','Monet Dark*','Monet Light*','MD3 Dark']
for i in range(14):
    setup(i);a=frame(0,.1);b=frame(1.7,.6)
    dif=sum(x!=y for x,y in zip(a,b));unique=len(set(a[k:k+4] for k in range(0,len(a),4)))
    assert dif>100 and unique>8,(i,dif,unique)
    print(f'{i:02} {names[i]}: {unique} colors, {dif} changed RGBA bytes')
    imgs.append(a)
if len(sys.argv)>1:
    from PIL import Image,ImageDraw
    sheet=Image.new('RGB',(5*(W+16),3*(H+34)),(24,25,30));dd=ImageDraw.Draw(sheet)
    for i,buf in enumerate(imgs):
        x=(i%5)*(W+16)+8;y=(i//5)*(H+34)+8
        sheet.paste(Image.frombytes('RGBA',(W,H),buf).transpose(Image.Transpose.FLIP_TOP_BOTTOM).convert('RGB'),(x,y));dd.text((x,y+H+5),names[i],fill=(240,240,240))
    sheet.save(sys.argv[1])
print('All 14 animated shader presets rendered (deco9er uses separate vectors), synthetic fixture only; * Monet previews use fallback tones.')
