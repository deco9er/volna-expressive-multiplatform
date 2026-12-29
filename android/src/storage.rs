//! Typed bridge for app-private DB; no filesystem or plaintext fallback.
use jni::objects::{JClass, JObject, JString, JValue};
use jni::JNIEnv;
#[path = "theme_ids.rs"]
mod theme_ids;

fn call<T>(f: impl FnOnce(&mut JNIEnv, JClass, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    crate::sys::with_env(|env, activity| {
        // Cargo's native threads are attached permanently. Do not accumulate local refs there.
        env.with_local_frame(12, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("io.github.spolzermod.yamusicrs.SessionStore")?;
            let class = env.call_method(loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
            f(env, JClass::from(class), activity)
        })
    })
}
pub fn get_theme() -> i32 {
    call(|env, c, a| env.call_static_method(c, "getTheme", "(Landroid/content/Context;)I", &[a.into()])?.i())
        .filter(|&v| theme_ids::valid(v))
        .unwrap_or(14)
}
pub fn set_theme(i: i32) -> bool {
    if !theme_ids::valid(i) { return false; }
    call(|env, c, a| env.call_static_method(c, "setTheme", "(Landroid/content/Context;I)Z", &[a.into(), i.into()])?.z()).unwrap_or(false)
}
pub fn get_particle_background() -> bool {
    call(|env, c, a| env.call_static_method(c, "getParticleBackground", "(Landroid/content/Context;)Z", &[a.into()])?.z()).unwrap_or(true)
}
pub fn set_particle_background(enabled: bool) -> bool {
    call(|env, c, a| env.call_static_method(c, "setParticleBackground", "(Landroid/content/Context;Z)Z", &[a.into(), enabled.into()])?.z()).unwrap_or(false)
}
pub fn clear() -> bool {
    call(|env, c, a| env.call_static_method(c, "clearSession", "(Landroid/content/Context;)Z", &[a.into()])?.z()).unwrap_or(false)
}

/// Own client configuration. No Debug to avoid displaying credentials.
#[derive(Clone)]
pub struct OAuthConfig {
    pub client_id:String,
    pub binding:String,
    pub client_secret:Option<String>,
}
fn valid_binding(value:&str)->bool{
    value.len()==32 && value.bytes().all(|c|c.is_ascii_digit()||(b'a'..=b'f').contains(&c))
}
fn valid_id(id:&str)->bool{
    !id.is_empty()&&id.len()<=256&&id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_')
}
fn valid_secret(secret:&str)->bool{
    !secret.is_empty()&&secret.len()<=512&&secret.bytes().all(|c|c.is_ascii_graphic())
}
fn parse_oauth_config(payload:&str)->Result<Option<OAuthConfig>,()>{
    if payload.is_empty(){return Ok(None);}
    let (binding,rest)=payload.split_once('\n').ok_or(())?;
    let (id,secret)=rest.split_once('\n').ok_or(())?;
    if !valid_binding(binding)||!valid_id(id)||(!secret.is_empty()&&!valid_secret(secret)){return Err(());}
    Ok(Some(OAuthConfig{client_id:id.to_owned(),binding:binding.to_owned(),client_secret:(!secret.is_empty()).then(||secret.to_owned())}))
}
pub fn load_oauth_config()->Result<Option<OAuthConfig>,()>{
    call(|env,c,a|{
        let obj=env.call_static_method(c,"loadOAuthConfig","(Landroid/content/Context;)Ljava/lang/String;",&[a.into()])?.l()?;
        if obj.is_null(){return Ok(Err(()));}
        let js=JString::from(obj);let payload:String=env.get_string(&js)?.into();
        Ok(parse_oauth_config(&payload))
    }).unwrap_or(Err(()))
}
pub fn save_oauth_config(id:&str,secret:Option<&str>)->bool{
    if !valid_id(id)||secret.is_some_and(|s|!valid_secret(s)){return false;}
    call(|env,c,a|{
        let id=env.new_string(id)?;let secret=env.new_string(secret.unwrap_or(""))?;
        env.call_static_method(c,"saveOAuthConfig","(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Z",
             &[a.into(),JValue::Object(&id),JValue::Object(&secret)])?.z()
    }).unwrap_or(false)
}
pub fn clear_oauth_config()->bool{
    call(|env,c,a|env.call_static_method(c,"clearOAuthConfig","(Landroid/content/Context;)Z",&[a.into()])?.z()).unwrap_or(false)
}
/// Unbound and retired-version sessions cannot be restored.
fn valid_scope(scope:&str)->bool { matches!(scope,"public"|"rs") }
fn parse_bound_session(payload: &str, now: u64) -> Result<Option<(String, u64, Option<String>, String)>, ()> {
    if payload.is_empty() { return Ok(None); }
    let (expiry, rest) = payload.split_once('\n').ok_or(())?;
    let expiry = expiry.parse::<u64>().map_err(|_| ())?;
    let (binding, rest) = rest.split_once('\n').ok_or(())?;
    let (scope, token) = rest.split_once('\n').ok_or(())?;
    if !valid_scope(scope) { return Err(()); }
    if token.is_empty() || token.contains('\n') || token.contains('\r') || !valid_binding(binding) { return Err(()); }
    if expiry <= now { return Ok(None); }
    Ok(Some((token.to_owned(), expiry, Some(binding.to_owned()), scope.to_owned())))
}
pub fn load_bound() -> Result<Option<(String, u64, Option<String>, String)>, ()> {
    call(|env, c, a| {
        let obj = env.call_static_method(c, "loadBoundSessionWithExpiry", "(Landroid/content/Context;)Ljava/lang/String;", &[a.into()])?.l()?;
        if obj.is_null() { return Ok(Err(())); }
        let js = JString::from(obj);
        let payload: String = env.get_string(&js)?.into();
        Ok(parse_bound_session(&payload, yamusic_core::config::now_secs()))
    }).unwrap_or(Err(()))
}
/// The Java store rechecks an OAuth binding against the decrypted current configuration
/// before persisting, so stale grants cannot be saved after replacement or reset.
pub fn save_bound(access: &str, expires: Option<u64>, binding: Option<&str>, scope:&str) -> bool {
    if !valid_scope(scope) { return false; }
    let Some(expiry) = expires.filter(|&t| t > yamusic_core::config::now_secs()) else { return false; };
    let Ok(until) = i64::try_from(expiry) else { return false; };
    let Some(binding)=binding.filter(|b|valid_binding(b)) else{return false;};
    call(|env, c, a| {
        let token = env.new_string(access)?;
        let revision = env.new_string(binding)?;
        let scope = env.new_string(scope)?;
        env.call_static_method(c, "saveSessionBound", "(Landroid/content/Context;Ljava/lang/String;JLjava/lang/String;Ljava/lang/String;)Z",
            &[a.into(), JValue::Object(&token), until.into(), JValue::Object(&revision), JValue::Object(&scope)])?.z()
    }).unwrap_or(false)
}

// App-only gain. Never write the Android system stream volume on launch.
pub fn get_volume() -> f32 {
    std::fs::read_to_string(yamusic_core::config::dir().join("volume")).ok()
        .and_then(|v| v.parse::<f32>().ok()).filter(|v| (0.0..=1.0).contains(v)).unwrap_or(1.0)
}
pub fn set_volume(value: f32) {
    let base = yamusic_core::config::dir();
    let _ = std::fs::create_dir_all(&base);
    let _ = std::fs::write(base.join("volume"),value.to_string());
}
