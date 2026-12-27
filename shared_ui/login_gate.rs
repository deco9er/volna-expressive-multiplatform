//! Shared, local auth gate. Nothing here contacts a service or accepts a token as proof of login.
use std::time::{Duration,Instant};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Startup { ConfigRequired, VerifyStored, RequestCode }
pub fn startup(configured:bool, stored:bool)->Startup {
    if !configured { Startup::ConfigRequired }
    else if stored { Startup::VerifyStored }
    else { Startup::RequestCode }
}

/// Only a successful current account request may open the application.
pub fn unlock(configured:bool, verifying:bool, current_grant:bool, account_ready:bool, uid:&str)->bool {
    configured && verifying && current_grant && account_ready && !uid.trim().is_empty()
}

/// PKCE lacks a client-secret refresh mechanism: only a known future expiry
/// permits a stored, pending or active access token.
pub fn session_live(expires:Option<u64>, now:u64)->bool {
    expires.is_some_and(|t|t>now)
}

pub fn deadline(now:Instant, seconds:u64)->Option<Instant>{
    if seconds == 0 { None } else { now.checked_add(Duration::from_secs(seconds)) }
}

pub fn code_live(configured:bool, locked:bool, code:&str, expires:Option<Instant>, now:Instant)->bool{
    configured && locked && !code.trim().is_empty() && expires.is_some_and(|at| now < at)
}

pub fn poll_wait(now:Instant, expires:Instant, interval:u64)->Option<Duration>{
    expires.checked_duration_since(now).filter(|left|!left.is_zero())
        .map(|left|left.min(Duration::from_secs(interval.max(1))))
}

pub fn rejected_account(e:&str)->bool {
    e=="Яндекс не узнал токен — нужно войти заново"
        || ["нет доступа (HTTP 401 ", "нет доступа (HTTP 401)", "HTTP 401 ", "HTTP 401:"]
            .iter().any(|prefix|e.starts_with(prefix))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn mandatory_start_and_ready(){
        assert_eq!(startup(false,false),Startup::ConfigRequired);
        assert_eq!(startup(false,true),Startup::ConfigRequired);
        assert_eq!(startup(true,false),Startup::RequestCode);
        assert_eq!(startup(true,true),Startup::VerifyStored);
        assert!(!unlock(false,true,true,true,"account"));
        assert!(!unlock(true,false,true,true,"account"));
        assert!(!unlock(true,true,false,true,"account"));
        assert!(!unlock(true,true,true,false,"account"));
        assert!(!unlock(true,true,true,true,""));
        assert!(unlock(true,true,true,true,"account"));
    }
    #[test]fn pkce_requires_known_future_session_expiry(){
        assert!(!session_live(None,100));
        assert!(!session_live(Some(0),100));
        assert!(!session_live(Some(99),100));
        assert!(!session_live(Some(100),100));
        assert!(session_live(Some(101),100));
        assert!(!session_live(Some(101),101));
    }
    #[test]fn no_device_action_on_empty_expired_or_unconfigured_code(){
        let t=Instant::now();
        let expire=deadline(t,300).unwrap();
        assert!(code_live(true,true,"SYNTHETIC",Some(expire),t));
        assert!(!code_live(false,true,"SYNTHETIC",Some(expire),t));
        assert!(!code_live(true,false,"SYNTHETIC",Some(expire),t));
        assert!(!code_live(true,true," ",Some(expire),t));
        assert!(!code_live(true,true,"SYNTHETIC",None,t));
        assert!(!code_live(true,true,"SYNTHETIC",Some(expire),expire));
        assert!(deadline(t,0).is_none());
    }
    #[test]fn poll_wait_never_runs_past_deadline(){
        let t=Instant::now();let expires=deadline(t,3).unwrap();
        assert_eq!(poll_wait(t,expires,10),Some(Duration::from_secs(3)));
        assert_eq!(poll_wait(t,expires,1),Some(Duration::from_secs(1)));
        assert_eq!(poll_wait(expires,expires,1),None);
    }
    #[test]fn only_definitive_rejection_drops_stored_session(){
        for e in ["HTTP 401 Unauthorized","HTTP 401:","нет доступа (HTTP 401) — токен","Яндекс не узнал токен — нужно войти заново"]{assert!(rejected_account(e));}
        for e in ["сеть: таймаут","HTTP 403 Forbidden","нет доступа (HTTP 403 Forbidden) — токен","HTTP 429: токен","HTTP 503","HTTP 4010"]{assert!(!rejected_account(e));}
    }
}
