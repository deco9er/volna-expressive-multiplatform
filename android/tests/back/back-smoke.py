"""Actual native UI taps plus explicit simulation of JNI→Slint handle_back()."""
import os, asyncio, json, pathlib, base64, itertools
from mcp import ClientSession
from mcp.client.streamable_http import streamablehttp_client
q=pathlib.Path(__file__).parent
out=q/'back';out.mkdir(exist_ok=True)
theme=os.getenv('QA_THEME','0'); guest=os.getenv('QA_GUEST','0')=='1'; prefix=theme+('-guest' if guest else '-local'); ids=itertools.count(1)
tests=[]
async def cmd(op,**kw):
 ix=next(ids)
 tmp=q/'back-in.tmp';tmp.write_text(json.dumps(dict(id=ix,op=op,**kw),ensure_ascii=False));tmp.replace(q/'back-in.json')
 for _ in range(120):
  await asyncio.sleep(.035)
  if (q/'back-out.json').exists():
   ans=json.loads((q/'back-out.json').read_text())
   if ans.get('id')==ix:
    assert not ans.get('error'),ans
    return ans['state']
 raise TimeoutError(op)
async def yes(name,result):
 print(name,'PASS' if result else 'FAIL',flush=True)
 tests.append(dict(name=name,pass_=bool(result)))
 return result
async def main():
 async with streamablehttp_client('http://127.0.0.1:33283/mcp') as (r,w,_), ClientSession(r,w) as c:
  await c.initialize()
  async def call(n,**kw):
   ans=await c.call_tool(n,kw);assert not ans.isError,(n,ans.content)
   if n=='take_screenshot':return base64.b64decode(ans.content[0].data)
   return json.loads(ans.content[0].text) if ans.content and ans.content[0].text.startswith('{') else {}
  wh=(await call('list_windows'))['windowHandles'][0];win=await call('get_window_properties',windowHandle=wh); root=win['rootElementHandle']
  async def tree():return (await call('get_element_tree',elementHandle=root,maxElements=2000))['elements']
  def labels(j,role):return [e.get('accessibleLabel') for e in j if e.get('accessibleRole')==role and e.get('computedOpacity',1)>0.01]
  def box(e):
   p=e['absolutePosition'];s=e['size'];return p.get('x',0),p.get('y',0),s['width'],s['height']
  async def tap(label,bottom=False,top=False,role='Button',optional=False):
   es=[e for e in await tree() if e.get('accessibleRole')==role and e.get('accessibleLabel')==label]
   if not es and optional:return False
   assert es,(label,labels(await tree(),role))
   es.sort(key=lambda e:box(e)[1],reverse=bottom)
   if top:es.sort(key=lambda e:box(e)[1])
   print('tap',label,box(es[0]),flush=True)
   await call('click_element',elementHandle=es[0]['handle']); await asyncio.sleep(.3);return True
  async def snapshot(name): (out/f'{prefix}-{name}.png').write_bytes(await call('take_screenshot',windowHandle=wh,imageMimeType='image/png'))
  async def buttons(*need):return set(need).issubset(labels(await tree(),'Button'))
  async def texts(*need):return set(need).issubset(labels(await tree(),'Text'))
  async def back(): 
   state=await cmd('back'); await asyncio.sleep(.13); print('BACK state',state,flush=True)
   return state
  def bg(s):return s['events'].count('background-app')
  # Overlay/route navigation must never depend on focus state.
  await tap('Поиск',bottom=True)
  assert any(x.get('accessibleRole')=='TextInput' for x in await tree())
  inp=next(x for x in await tree() if x.get('accessibleRole')=='TextInput')
  await call('click_element',elementHandle=inp['handle']);await call('set_element_value',elementHandle=inp['handle'],value='локальный тест')
  s=await back()
  await yes('Back while search input focused: local search -> Home, not exit',not s['shown'] and bg(s)==0 and await buttons('Профиль и оформление'))
  await tap('Поиск',bottom=True)
  if not guest:
   await tap('инди')
   s=await cmd('root_state'); await yes('Search suggestion invokes local mock query',any(x=='action:query:инди' for x in s['events']) and s['shown'])
   # Open a local child from actual result callback/model. Test the actual visual Back call.
   await cmd('page',title='Тестовая детальная карточка');s=await back()
   await yes('Search detail -> previous result page',s['shown'] and s['title']=='Результаты тестового поиска' and bg(s)==0)
   s=await back();await yes('Search results -> search landing, no exit',not s['shown'] and any(x.get('accessibleRole')=='TextInput' for x in await tree()) and bg(s)==0)
   s=await back();await yes('Search landing -> Home, no exit',not s['shown'] and await buttons('Профиль и оформление') and bg(s)==0)
  else:
   s=await back();await yes('Guest search -> home, no exit',not s['shown'] and bg(s)==0 and await buttons('Профиль и оформление'))
  await tap('Коллекция',bottom=True)
  if not guest:
   await tap('Мне нравится');s=await cmd('root_state');await yes('Collection opens detail',s['shown'] and s['title']=='Сценарий: likes')
   s=await back();await yes('Detail -> Collection',s['shown'] and s['title']=='Коллекция' and bg(s)==0)
   await tap('Радио');s=await back();
   print('RADIO RETURN',s,flush=True)
   await yes('Radio Back stays in app',bg(s)==0)
   await yes('Radio Back restores Collection',s['shown'] and s['title']=='Коллекция')
   await tap('Коллекция',bottom=True);s=await back()
   await yes('Collection root Back goes Home not exit',not s['shown'] and await buttons('Профиль и оформление') and bg(s)==0)
  else:
   s=await back();await yes('Guest collection -> Home not exit',not s['shown'] and await buttons('Профиль и оформление') and bg(s)==0)
  await tap('Профиль и оформление');s=await back();await yes('Appearance closes first',not s['appearance'] and bg(s)==0)
  await tap('Профиль и оформление');await tap('Профиль и настройки' if not guest else 'Войти в аккаунт',optional=True) 
  # The guest account entry can be opened through different labels in theme picker.
  if guest:
   s=await cmd('root_state')
   if not s['auth']:
    j=await tree(); print('guest picker options',labels(j,'Button'),flush=True)
    label=next((x for x in labels(j,'Button') if x and ('Войти' in x or 'Аккаунт' in x)),None)
    if label:await tap(label)
   s=await cmd('root_state');print('Guest auth',s,flush=True)
   if s['auth']:
    s=await back();await yes('Guest auth Back closes login',not s['auth'] and bg(s)==0)
   elif s['appearance']:
    await back()
  else:
   s=await cmd('root_state');assert s['profile']==1,s
   await tap('Настройки');s=await cmd('root_state');assert s['profile']==2,s
   await tap('Тема приложения');s=await back();await yes('Theme picker Back returns settings',not s['appearance'] and s['profile']==2 and bg(s)==0)
   await tap('Эквалайзер');s=await back();await yes('EQ Back returns settings',s['profile']==2 and bg(s)==0)
   await tap('Качество звука');s=await back();await yes('Quality Back returns settings',s['profile']==2 and bg(s)==0)
   # System back order for secondary about/confirmation sheets.
   await cmd('set',values={'Prof.about_open':True});s=await back();await yes('About overlay Back returns settings',not s['about'] and s['profile']==2 and bg(s)==0)
   s=await back();await yes('Settings Back returns profile',s['profile']==1 and bg(s)==0)
   await tap('Выйти из аккаунта');s=await back();await yes('Logout confirmation Back closes without logout',not s['logout'] and s['profile']==1 and 'UNEXPECTED-logout' not in s['events'] and bg(s)==0)
   s=await back();await yes('Profile Back returns underlying route',s['profile']==0 and bg(s)==0)
   await tap('Главная',bottom=True)
   # Every app-owned modal should close without loss of base route, including viewer.
   await tap('Коллекция',bottom=True)
   for field in ['viewer_open','menu_open','pick_open','artists_open','about_open','sort_open']:
    await cmd('set',values={'Pages.'+field:True});s=await back()
    key={'viewer_open':'viewer','menu_open':'pages_menu','pick_open':'pick','artists_open':'artists','about_open':'pages_about','sort_open':'sort'}[field]
    await yes('Global modal '+field+' closes only itself',not s[key] and s['shown'] and s['title']=='Коллекция' and bg(s)==0)
   await tap('Главная',bottom=True)
   await tap('Открыть плеер');await tap('Ещё действия');s=await back();await yes('Expanded player overflow closes before player',await buttons('Свернуть плеер','Ещё действия') and bg(s)==0)
   await tap('Ещё действия');await tap('Очередь');await tap('Ещё действия');s=await back();await yes('Queue overflow closes before queue',await buttons('Назад к плееру','Ещё действия') and bg(s)==0)
   s=await back();await yes('Queue Back returns full player',await buttons('Свернуть плеер','Ещё действия') and bg(s)==0)
   await tap('Ещё действия');await tap('Таймер сна');s=await back();await yes('Sleep modal Back returns full player',await buttons('Свернуть плеер','Ещё действия') and bg(s)==0)
   s=await back();await yes('Expanded player Back returns Home',await buttons('Главная','Открыть плеер') and bg(s)==0)
  # At root first back only hints. A transition after arming disarms; no accidental exit.
  s=await back();await yes('Root first Back shows hint, no background',(await texts('Нажмите «Назад» ещё раз, чтобы свернуть')) and bg(s)==0)
  await snapshot('root-first-back')
  await tap('Поиск',bottom=True);s=await back();await yes('Route navigation resets exit arming',bg(s)==0 and await buttons('Профиль и оформление'))
  s=await back();await yes('Root after inner Back still does not background',bg(s)==0)
  await cmd('set',values={'App.qa_foreground':False});s=await back()
  await yes('Back while app background ignored; disarms pending root',bg(s)==0 and not (await texts('Нажмите «Назад» ещё раз, чтобы свернуть')))
  await cmd('set',values={'App.qa_foreground':True});s=await back()
  await yes('Return to foreground requires new first Back',bg(s)==0 and (await texts('Нажмите «Назад» ещё раз, чтобы свернуть')))
  # Wait out double-tap window, verify again, then invoke immediately.
  await asyncio.sleep(2.0)
  s=await back();await yes('First root Back after window resets',bg(s)==0)
  s=await back();await yes('Intentional two root Back events request background exactly once',bg(s)==1)
  await snapshot('root-return')
  print('RESULT',tests,flush=True)
  (out/f'{prefix}-report.json').write_text(json.dumps(tests,ensure_ascii=False,indent=2))
  assert all(t['pass_'] for t in tests),[t['name'] for t in tests if not t['pass_']]
asyncio.run(main())
