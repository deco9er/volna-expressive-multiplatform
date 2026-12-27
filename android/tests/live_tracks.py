"""Run production live-result assembly and track taps against fake catalog/playback."""
from pathlib import Path
import tempfile, subprocess, sys
src = (Path(__file__).resolve().parents[1]/'src/pages.rs').read_text(encoding='utf-8')
live = src[src.index('fn search_live('):src.index('fn search(api:')]
tap = src[src.index('fn track(b:'):src.index('fn menu(b:')]
fixture = r'''
use std::cell::RefCell;
const SEARCH_ERROR:&str="error"; const SUGGEST:i32=15; const ROWS:i32=1;
#[derive(Clone, Default)] struct LCard {title:String,target:String,subtitle:String}
fn lcard_from(c:&LCard)->LCard{c.clone()}
#[derive(Clone)] struct Track {id:String,cover:String}
#[derive(Clone)] struct Block {title:String,tracks:Vec<Track>,cards:Vec<LCard>}
impl Block {
 fn tracks(t:&str,tracks:Vec<Track>)->Self{Self{title:t.into(),tracks,cards:vec![]}}
 fn cards(_:i32,t:&str,cards:Vec<LCard>)->Self{Self{title:t.into(),cards,tracks:vec![]}}
}
struct PageData(Vec<Block>);
impl PageData { fn new(_:&str,b:Vec<Block>)->Self{Self(b.into_iter().filter(|b|!b.tracks.is_empty()||!b.cards.is_empty()).collect())} }
struct Api;
impl Api {
 fn live_tracks(&self,q:&str)->Result<Vec<Track>,String>{
  if q=="text"||q=="fail"{return Err("offline".into())}
  Ok(["one","two"].into_iter().map(|id|Track{id:id.into(),cover:format!("cover-{id}")}).collect())
 }
 fn search_suggest(&self,q:&str)->Result<(Option<LCard>,Vec<String>),String>{
  if q=="music"||q=="fail"{return Err("offline".into())}
  Ok((None,vec!["Песня".into(),"песня".into()]))
 }
}
#[derive(PartialEq)] enum Key{Search}
struct Ui;
impl Ui{fn upgrade(&self)->Option<&Self>{Some(self)} fn invoke_refocus(&self){}}
struct State {track:Option<Track>}
#[derive(Debug,PartialEq)] enum Cmd{PlayPause,SetPlaying(bool),Start(String)}
struct Player {current:Option<Track>,events:Vec<Cmd>}
impl Player{
 fn state(&self)->State{State{track:self.current.clone()}}
 fn send(&mut self,c:Cmd){self.events.push(c)}
}
struct St {key:Key,ui:Ui,player:Player,data:PageData}
impl St {
 fn top(&self)->Option<&Self>{Some(self)}
 fn block(&self,i:usize)->Option<Block>{self.data.0.get(i).cloned()}
 fn list_source(&self)->((),String,String){((),String::new(),String::new())}
 fn play(&mut self,t:Vec<Track>,i:usize,_:(),_:String,_:String){
  self.player.current=Some(t[i].clone());self.player.send(Cmd::Start(t[i].id.clone()));
 }
}
thread_local!{static S:RefCell<St>=RefCell::new(St{key:Key::Search,ui:Ui,player:Player{current:None,events:vec![]},data:search_live(&Api,"пе").unwrap()});}
fn with(f:impl FnOnce(&mut St)){S.with(|s|f(&mut s.borrow_mut()))}
#[test] fn tracks_first_and_hints_clickable(){
 let data=search_live(&Api,"пе").unwrap().0;
 assert_eq!(data[0].tracks[1].cover,"cover-two");
 assert_eq!(data[1].cards.len(),2);
 assert_eq!(data[1].cards[0].target,"query:Песня");
}
#[test] fn selected_row_plays_and_duplicate_tap_does_not_pause(){
 track(0,1);track(0,1);track(0,99);
 with(|s|assert_eq!(s.player.events,vec![Cmd::Start("two".into()),Cmd::SetPlaying(true)]))
}
#[test] fn partial_failure(){
 assert!(!search_live(&Api,"text").unwrap().0[0].cards.is_empty());
 assert!(!search_live(&Api,"music").unwrap().0[0].tracks.is_empty());
 assert!(search_live(&Api,"fail").is_err());
}
'''
with tempfile.TemporaryDirectory() as t:
    p=Path(t)/'fixture.rs'
    p.write_text(fixture+live+tap,encoding='utf-8')
    exe=p.with_suffix('.exe' if sys.platform=='win32' else '')
    subprocess.run(['rustc','--edition=2021','--test',str(p),'-o',str(exe)],check=True)
    subprocess.run([str(exe)],check=True)
