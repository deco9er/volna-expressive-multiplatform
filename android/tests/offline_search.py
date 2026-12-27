"""Compile the unmodified production search callbacks against a local deterministic fake transport."""
from pathlib import Path
import tempfile, subprocess, sys
base=Path(__file__).resolve().parent
src=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else base.parent/'src'
pages=(src/'pages.rs').read_text()
loaded=pages[pages.index('    fn loaded(&mut self,'):pages.index('    /// Показать верх стека')]
search=pages[pages.index('const SEARCH_LANDING_ERROR:'):pages.index('// ---------- модели для Slint ----------')]
head=r'''
use std::{cell::RefCell, collections::HashMap, sync::{Arc,OnceLock,mpsc::{self,Sender}},time::Duration};
#[path=r"MODPATH"] mod search_flow;
use search_flow::{Edit,Mode,SearchFlow};
#[allow(dead_code)]
#[derive(Clone,Debug,Hash,PartialEq,Eq)] enum Key { Search,Other,Results(String),Collection,LocalArtists }
#[derive(Clone,Debug,PartialEq)] struct PageData(&'static str);
const TEXT:i32=21; const HEADING:i32=25; const LOCAL_TITLE:&str="Любимые исполнители · локально";
struct Block { text:String, link:Option<Key> }
impl Block {
 fn new(_:i32,text:&str)->Self {Self{text:text.into(),link:None}}
 fn more(mut self,key:Key)->Self {self.link=Some(key);self}
}
impl PageData {
 fn matching_suggestions(&self,q:&str)->Option<Self>{
  self.0.to_lowercase().starts_with(&q.trim().to_lowercase()).then(||self.clone())
 }
 fn new(title:&'static str,blocks:Vec<Block>)->Self {
  // The actual V8 collection failure callback must preserve a route to
  // local artists independent of server response. Verify its emitted model.
  assert_eq!(title,"Коллекция");
  assert_eq!(blocks.len(),2);
  assert!(blocks.iter().any(|b|b.link==Some(Key::LocalArtists) && b.text==LOCAL_TITLE));
  assert!(blocks.iter().any(|b|b.text=="Коллекция сервера сейчас недоступна"));
  Self(title)
 }
}
struct Entry {id:u64,key:Key,search:SearchFlow,search_timer:slint::Timer,data:Option<PageData>,error:String,scroll:f32}
impl Entry { fn search()->Self{ Self{id:search_flow::fresh_page_id(),key:Key::Search,search:SearchFlow::default(),search_timer:Default::default(),data:None,error:String::new(),scroll:0.} } }
struct St {stack:Vec<Entry>,cache:HashMap<Key,PageData>,api:Arc<()>,shows:usize}
impl St {
 fn top(&self)->Option<&Entry>{self.stack.last()}
 fn show(&mut self){ self.shows+=1; }
 LOADED
}
thread_local!{static STATE: RefCell<Option<St>> = const {RefCell::new(None)};}
fn with<R>(f:impl FnOnce(&mut St)->R)->Option<R>{STATE.with(|s|s.borrow_mut().as_mut().map(f))}
mod slint{
 pub enum TimerMode {SingleShot}
 #[derive(Default)] pub struct Timer(pub Option<Box<dyn Fn()>>);
 impl Timer{pub fn stop(&mut self){self.0=None;}
 pub fn start(&mut self,_:TimerMode,_:std::time::Duration,f:impl Fn()+'static){self.0=Some(Box::new(f));}}
 pub fn invoke_from_event_loop(f:impl FnOnce()+Send+'static)->Result<(),()>{super::UI.get().unwrap().send(Box::new(f)).map_err(|_|())}
}
type Reply=Result<PageData,String>;
static NET:OnceLock<Sender<(String,Sender<Reply>)>>=OnceLock::new();
static UI:OnceLock<Sender<Box<dyn FnOnce()+Send>>>=OnceLock::new();
fn fetch(_:&(),_:&str,k:&Key)->Reply{let Key::Results(q)=k else{panic!()};let(tx,rx)=mpsc::channel(); NET.get().unwrap().send((q.clone(),tx)).unwrap();rx.recv().unwrap()}
fn search_live(api:&(),q:&str)->Reply{fetch(api,"",&Key::Results(format!("live:{q}")))}
fn log(_:String){}
'''
tests=r'''
#[test]
fn signed_in_search_entry_callbacks_with_fake_catalogue() {
 let(net,req)=mpsc::channel(); NET.set(net).unwrap();
 let(tx,ui)=mpsc::channel(); assert!(UI.set(tx).is_ok());
 let page=Entry::search();let id=page.id;
 STATE.with(|s|*s.borrow_mut()=Some(St{stack:vec![page],cache:HashMap::new(),api:Arc::new(()),shows:0}));
 let edit=|q:&str|search_edited(q.into(),SEARCH_DEBOUNCE);
 let enter=|q:&str|search_edited(q.into(),Duration::ZERO);
 let pending=|q:&str|{let(word,reply)=req.recv_timeout(Duration::from_secs(2)).unwrap();assert_eq!(q,word);reply};
 let drain=||ui.recv_timeout(Duration::from_secs(2)).unwrap()();
 let snapshot=||with(|s|{let e=s.top().unwrap(); (e.search.input().to_string(),e.data.as_ref().map(|d|d.0),e.error.clone())}).unwrap();
 edit("а");edit("альбом"); assert!(req.try_recv().is_err());
 enter("альбом");let first=pending("альбом");enter("альбом");
 with(|s|s.loaded(id,Key::Search,Ok(PageData("популярное"))));
 assert_eq!(snapshot(),("альбом".into(),None,"".into()));
 first.send(Ok(PageData("альбомы"))).unwrap();drain();
 assert_eq!(snapshot(),("альбом".into(),Some("альбомы"),"".into()));
 with(|s|s.loaded(id,Key::Search,Ok(PageData("подборки"))));
 assert_eq!(snapshot().1,Some("альбомы"));
 enter("новое"); let stale=pending("новое");
 enter("последнее"); assert!(req.try_recv().is_err());
 stale.send(Ok(PageData("старый ответ"))).unwrap();drain();
 assert_eq!(snapshot(),("последнее".into(),None,"".into()));
 let good=pending("последнее");
 good.send(Err("SENSITIVE INTERNAL URL".into())).unwrap();drain();
 let e=snapshot();assert!(e.1.is_none());assert_eq!(e.2,SEARCH_ERROR);

 enter("последнее");let retry=pending("последнее");assert!(snapshot().2.is_empty());
 retry.send(Ok(PageData("успех"))).unwrap();drain();assert_eq!(snapshot().1,Some("успех"));assert!(snapshot().2.is_empty());
 edit("");assert_eq!(snapshot(),("".into(),Some("подборки"),"".into()));
 enter("архив");let old=pending("архив");
 // Hidden entry gets the right result, without redrawing the current page.
 let shows=with(|s|{s.stack.push(Entry::search());s.shows}).unwrap();
 old.send(Ok(PageData("архив"))).unwrap();drain();
 with(|s|{assert_eq!(s.shows,shows);assert!(s.stack.last().unwrap().data.is_none());s.stack.pop();});
 assert_eq!(snapshot(),("архив".into(),Some("архив"),"".into()));
 enter("ушёл");let gone=pending("ушёл");
 with(|s|{s.stack.clear();s.cache.clear();s.stack.push(Entry::search());});
 gone.send(Ok(PageData("не должно появиться"))).unwrap();drain();
 with(|s|s.loaded(id,Key::Search,Ok(PageData("чужие подсказки"))));
 assert_eq!(snapshot(),("".into(),None,"".into()));
 with(|s|assert!(s.cache.is_empty())); assert!(req.try_recv().is_err());
 // Simulate the timer firing, without Enter. A failed landing is independent and
 // must be shown as an idle error when the user clears the successful query.
 let fresh=with(|s|s.top().unwrap().id).unwrap();
 edit("самотёк");
 let tick=with(|s|s.stack.last_mut().unwrap().search_timer.0.take()).flatten().unwrap();
 tick(); let delayed=pending("live:самотёк");
 with(|s|s.loaded(fresh,Key::Search,Err("внутренний адрес".into())));
 delayed.send(Ok(PageData("результат"))).unwrap();drain();
 assert_eq!(snapshot(),("самотёк".into(),Some("результат"),"".into()));
 edit("");assert_eq!(snapshot(),("".into(),None,SEARCH_LANDING_ERROR.into()));
 // The production local ranking route must remain available on a failed
 // collection request, without showing a stale search or requiring network.
 with(|s| {
   let mut e=Entry::search();e.key=Key::Collection;let id=e.id;s.stack.push(e);
   s.loaded(id,Key::Collection,Err("synthetic unavailable".into()));
   assert_eq!(s.top().unwrap().data,Some(PageData("Коллекция")));
   assert!(s.top().unwrap().error.is_empty());
 });
}
'''
with tempfile.TemporaryDirectory() as t:
 p=Path(t)/'fixture.rs';p.write_text(head.replace('MODPATH',str(src/'search_flow.rs')).replace('LOADED',loaded)+search+tests)
 out=p.with_suffix('.exe' if sys.platform == 'win32' else '')
 subprocess.run(['rustc','--edition','2021','-A','unused_imports','--test',str(p),'-o',str(out)],check=True)
 subprocess.run([str(out),'--test-threads=1'],check=True)
