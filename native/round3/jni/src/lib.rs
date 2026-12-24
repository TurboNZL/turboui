//! The core for Kotlin: the four functions of `turbo.Core`. All of the glue is here and in Core.kt.

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jfloat, jfloatArray, jint, jstring};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
use turbo_app::{Action, App};

static APP: LazyLock<Mutex<App>> = LazyLock::new(Default::default);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn with<T>(f: impl FnOnce(&mut App, f64) -> T) -> T {
    let now = START.elapsed().as_secs_f64();
    f(&mut APP.lock().unwrap_or_else(|e| e.into_inner()), now)
}

fn string(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_turbo_Core_act(mut env: JNIEnv, _: JClass, code: jint, i: jint, x: jfloat, y: jfloat, text: JString) {
    let text: String = env.get_string(&text).map(Into::into).unwrap_or_default();
    if let Some(action) = Action::decode(code, i, x, y, text) {
        with(|app, now| app.act(action, now));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_turbo_Core_snapshot(mut env: JNIEnv, _: JClass) -> jstring {
    let s = with(|app, _| app.snapshot().to_string());
    string(&mut env, &s)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_turbo_Core_row(mut env: JNIEnv, _: JClass, i: jint) -> jstring {
    let s = with(|app, _| app.row(i.max(0) as usize));
    string(&mut env, &s)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_turbo_Core_motion(env: JNIEnv, _: JClass) -> jfloatArray {
    let v = with(|app, now| app.motion(now).to_vec());
    let Ok(out) = env.new_float_array(v.len() as i32) else { return std::ptr::null_mut() };
    let _ = env.set_float_array_region(&out, 0, &v);
    out.into_raw()
}
