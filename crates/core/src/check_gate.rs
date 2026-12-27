use std::sync::atomic::{AtomicBool,AtomicU64,Ordering};
pub struct Gate { enabled: AtomicBool, busy: AtomicBool, epoch: AtomicU64 }
impl Gate {
    pub const fn new() -> Self {
        Self { enabled: AtomicBool::new(false), busy:AtomicBool::new(false), epoch:AtomicU64::new(0) }
    }
    pub fn enabled(&self)->bool { self.enabled.load(Ordering::SeqCst) }
    pub fn set_enabled(&self,on:bool) {
        if self.enabled.swap(on,Ordering::SeqCst)!=on { self.epoch.fetch_add(1,Ordering::SeqCst); }
    }
    pub fn begin(&self,manual:bool)->Option<Ticket<'_>> {
        let epoch=self.epoch.load(Ordering::SeqCst);
        if (!manual && !self.enabled()) || self.busy.swap(true,Ordering::SeqCst) { return None; }
        let ticket=Ticket{gate:self,epoch,manual};
        if ticket.valid() { Some(ticket) } else { None }
    }
}
pub struct Ticket<'a>{gate:&'a Gate,epoch:u64,manual:bool}
impl Ticket<'_> {
    pub fn manual(&self)->bool { self.manual }
    pub fn valid(&self)->bool {
        self.gate.epoch.load(Ordering::SeqCst)==self.epoch && (self.manual || self.gate.enabled())
    }
}
impl Drop for Ticket<'_> { fn drop(&mut self){ self.gate.busy.store(false,Ordering::SeqCst); } }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn disabled_manual_and_single_inflight() {
        let g=Gate::new();assert!(g.begin(false).is_none());
        let a=g.begin(true).unwrap();assert!(a.valid());assert!(g.begin(true).is_none());
        drop(a);g.set_enabled(true);let a=g.begin(false).unwrap();
        assert!(a.valid());assert!(g.begin(true).is_none());
        g.set_enabled(false); assert!(!a.valid());g.set_enabled(true);assert!(!a.valid());
        drop(a);assert!(g.begin(false).unwrap().valid());
    }
}
