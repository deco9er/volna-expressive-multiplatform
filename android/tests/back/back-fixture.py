"""Offline Slint QA: UI callbacks exercise route rules using synthetic local page stack."""
import pathlib, json, os, time, datetime
base = pathlib.Path(__file__).with_name('mobile_qa.py')
src = pathlib.Path(os.environ['QA_ROOT']).resolve()
fixture = base.read_text().split('\nui.show()')[0].replace("p=q/'fixture.slint'","p=q/'back-fixture.slint'")
fixture = fixture.replace('p.write_text(f', """extra += ' in-out property <bool> qa-auth <=> self.auth-open; public function qa-back() { root.handle-back(); } callback qa-background(); background-app => { root.qa-background(); } ' 
p.write_text(f""")
exec(fixture)
control = q/'back-in.json'; result = q/'back-out.json'
for f in (control,result): f.unlink(missing_ok=True)
stack=[]
events=[]
def display(t, search=False, leaf=False):
 page(t,search)
 model=P.page; model.root=not leaf; P.page=model
def set_top(title, search=False, leaf=False):
 stack.clear(); stack.append((title,search,leaf)); display(*stack[-1])
def add(t, search=False, leaf=True):
 stack.append((t,search,leaf));display(*stack[-1])
def back():
 events.append('pages-back')
 if len(stack)>1:
  stack.pop();display(*stack[-1])
 else:
  stack.clear();P.shown=False; ui.qa_tab=0
def tab(i):
 i=int(i);events.append('tab:'+str(i));ui.qa_tab=i
 if i==0:stack.clear();P.shown=False
 elif i==3:set_top('Коллекция')
 else:set_top('Что послушать?',True)
def search():
 events.append('search');set_top('Поиск',True)
def action(s):
 s=str(s);events.append('action:'+s)
 if s.startswith('query:'):add('Результаты тестового поиска',True)
 else:add('Сценарий: '+s)
def pick_card(b,i):
 events.append(f'card:{b}:{i}');add('Тестовая детальная карточка')
ui.qa_navigation=tab;P.open_search=search;P.back=back;P.home_action=action;P.card=pick_card
P.search_edited=lambda s:events.append('edited:'+str(s))
P.search_submit=lambda s:action('query:'+str(s))
ui.Prof.logout=lambda:events.append('UNEXPECTED-logout')
if hasattr(ui,'qa_background'):ui.qa_background=lambda:events.append('background-app')
def state():
 return dict(stack=stack,events=events[:],now_toast=str(N.toast),shown=P.shown,
    title=str(P.page.title),query=str(P.query),profile=ui.Prof.screen,appearance=ui.Prof.appearance_open,
    logout=ui.Prof.logout_open,about=ui.Prof.about_open,auth=ui.qa_auth,
    viewer=P.viewer_open,sort=P.sort_open,pages_menu=P.menu_open,
    pick=P.pick_open,artists=P.artists_open,pages_about=P.about_open,
    playing=N.playing,theme=ui.qa_theme,tab=ui.qa_tab)
def tick():
 if not control.exists():return
 try:
  cmd=json.loads(control.read_text());control.unlink()
  ret=None
  if cmd['op']=='back':
   ret=ui.qa_back()
  elif cmd['op']=='root_state':
   pass
  elif cmd['op']=='set':
   for prop,v in cmd['values'].items():
    obj,attr=prop.split('.');ob=dict(Prof=ui.Prof,Pages=P,Now=N,App=ui)[obj];setattr(ob,attr,v)
  elif cmd['op']=='page':add(cmd['title'],cmd.get('search',False))
  else:raise ValueError(cmd)
  ans={'id':cmd['id'],'result':ret,'state':state()}
 except Exception as e:
  ans={'error':repr(e),'id':cmd.get('id')}
 tmp=result.with_suffix('.tmp');tmp.write_text(json.dumps(ans,ensure_ascii=False));tmp.replace(result)
timer=slint.Timer();timer.start(slint.TimerMode.Repeated,datetime.timedelta(milliseconds=20),tick)
ui.show();slint.native.run_event_loop()
