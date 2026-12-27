import os,sys,pathlib,time,re
from PIL import Image
import numpy as np
os.environ['SLINT_MCP_PORT']=os.getenv('QA_MCP_PORT','0')
import slint
if os.environ['SLINT_MCP_PORT']=='0':os.environ.pop('SLINT_MCP_PORT')
q=pathlib.Path(__file__).parent.resolve()
r=q.parent
src=pathlib.Path(os.environ['QA_ROOT']).resolve()
w,h=map(int,os.getenv('QA_SIZE','390x844').split('x'))
p=q/'fixture.slint'
theme_enabled='expressive-theme' in (src/'android/ui/app.slint').read_text()
extra=' expressive-theme <=> qa-theme; in-out property <int> qa-theme: 0; foreground-active: qa-foreground; in-out property <bool> qa-foreground:true;'  if theme_enabled else ''
p.write_text(f'import {{App, Now, Pages, Prof, T, PBlock, PRow, PCard}} from "{src}/android/ui/app.slint"; export {{Now, Pages, Prof, T, PBlock, PRow, PCard}}\nexport component Fixture inherits App {{width:{w}px;height:{h}px; logged-in: qa-logged; in-out property <bool> qa-logged: true; tab <=> qa-tab; in-out property <int> qa-tab; callback qa-navigation(int); tab-clicked(i) => {{ root.qa-navigation(i); }} {extra} }}')
m=slint.load_file(p,quiet=True)
ui=m.Fixture()
print('global/object', [x for x in dir(ui) if not x.startswith('_')],flush=True)
print('Now',[x for x in dir(ui.Now) if not x.startswith('_')],flush=True)
print('Pages',[x for x in dir(ui.Pages) if not x.startswith('_')],flush=True)
N=ui.Now
P=ui.Pages
# Match the offline icon bundle that the real Android Rust entrypoint supplies.
source_path=src/'android/src/local_identity.rs'
if source_path.exists():
 icons=N.icons
 for key,filename,colour,solid in re.findall(r'(\w+): tint\(include_str!\("\.\./assets-src/lucide/([^"]+)"\), "([^"]+)", (true|false)\)',source_path.read_text()):
  f=source_path.parent.parent/'assets-src/lucide'/filename
  if f.exists():
   svg=f.read_text().replace('currentColor',colour)
   if solid=='true':svg=svg.replace('fill="none"',f'fill="{colour}"')
   setattr(icons,key,slint.Image.load_from_svg_data(svg.encode()))
 N.icons=icons
# Fixture-only controls & records; nothing in this script calls the API.

N.has_track=os.getenv('QA_GUEST','0')!='1'
# Explicitly select a bundled CC0 photo as placeholder album art, not real song metadata.
if N.has_track:
 cover=src/'ui/expressive/photos'/os.getenv('QA_COVER','evening.jpg')
 if cover.exists():N.cover=slint.Image.load_from_path(cover);N.cover_big=N.cover
 N.bg=slint.Color('#9c473a')
N.title='Тестовый трек — синтетика'
N.artists='Локальный тест'
N.artist='Локальный тест'
N.source='Моя волна'
N.progress=.37
N.duration_ms=187000
N.position_text='1:09';N.duration_text='3:07'
N.playing=os.getenv('QA_PLAY','1')=='1'
ui.qa_logged=os.getenv('QA_GUEST','0')!='1'
ui.Prof.wave_motion=os.getenv('QA_MOTION','1')=='1'
if theme_enabled:
 ui.qa_theme=int(os.getenv('QA_THEME','0'));ui.qa_foreground=os.getenv('QA_FOREGROUND','1')=='1'
P.shown=False
N.play_pause=lambda: setattr(N,'playing',not N.playing)
N.toggle_repeat=lambda:setattr(N,'repeat',(N.repeat+1)%3)
N.toggle_shuffle=lambda:setattr(N,'shuffle',not N.shuffle)
N.like=lambda:setattr(N,'liked',not N.liked)
N.seek=lambda p:setattr(N,'progress',p)
# Exercise actual shared UI routes in a test harness without invoking any Rust business logic or network.
# Install callbacks only to represent deterministic local page model transitions.
def page(title,search=True):
 model=P.page
 try:
  if title=='Коллекция' and os.getenv('QA_COLLECTION','0')=='1':
   cards=slint.ListModel([m.PCard(title=lab,subtitle='Локальная тестовая карточка',cover=N.cover) for lab in ['Тестовый плейлист A','Тестовый альбом B','Тестовый плейлист C','Тестовый альбом D']]);
   rows=slint.ListModel([m.PRow(title=f'Тестовый трек {i}',subtitle='Локальный тест',id=f'qa-only-{i}',cover=N.cover) for i in range(1,7)])
   model.blocks=slint.ListModel([m.PBlock(kind=3,title='Тестовые сохранённые треки',rows=rows),m.PBlock(kind=1,title='Тестовые подборки',cards=cards)])
  else:
   cards=slint.ListModel([m.PCard(title='Тестовая коллекция',subtitle='Данные сценария',cover=N.cover)]);block=m.PBlock(kind=23,title='Локальный тест',cards=cards);model.blocks=slint.ListModel([block])
 except Exception as e: print('fixture list data unavailable',e,flush=True)
 d=dict(title=title,search=search,root=True,has_search=not search)
 for k,v in d.items():setattr(model,k,v)
 P.page=model;P.shown=True
if getattr(ui,'qa_navigation',None):
 def on_tab(ix):
  print('callback tab',ix,flush=True)
  ui.qa_tab=ix
  if ix==0:P.shown=False
  elif ix==1:page('Что послушать?',True)
  elif ix==3:page('Коллекция',False)
 ui.qa_navigation=on_tab
P.open_search=lambda:page('Поиск',True)
P.back=lambda:setattr(P,'shown',False)
if os.getenv('QA_ROUTE_LOG','0')=='1':
 route_file=q/'route-events.txt';route_file.write_text('')
 def event(s):
  with route_file.open('a') as f:f.write(str(s)+'\n')
 def action(s):
  s=str(s);event(s)
  if s.startswith('query:'):page('Результаты тестового поиска',True)
  elif s in ('likes','downloads','playlists','history','albums','artists','dislikes','saved','radio','wave'):page('Сценарий: '+s,False)
 P.home_action=action;P.search_submit=lambda s:action('query:'+str(s));P.search_edited=lambda s:event('edited:'+str(s))
 P.card=lambda b,i:event(f'card:{b}:{i}');P.more=lambda b:event(f'more:{b}')

def shot(name):
 im=Image.fromarray(np.asarray(ui.window.take_snapshot()));im.save(q/name)
 print('shot',name,im.size,flush=True)
ui.show()
if os.getenv('QA_MCP_PORT'):slint.native.run_event_loop()
else:shot('baseline.png')
