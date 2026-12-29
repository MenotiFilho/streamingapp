//! The JNI of `dev.streamingapp.tv.HostBridge`: translation, and nothing else.
//! The crate's one `unsafe` is the exported names and Android's log.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, CString};
use std::sync::Arc;

use host_core::ActionError;
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jlong, jstring};
use jni::{JNIEnv, JavaVM};

use crate::bridge::{guarded, refusal};
use crate::{Bridge, Callbacks};

static BRIDGE: Bridge = Bridge::new();

/// The app's `HostCallbacks`, callable from any of the Host's threads.
///
/// A Java exception is cleared and never described: describing writes it to
/// Android's log, and it may quote a Stream's address.
struct Java {
    vm: JavaVM,
    callbacks: GlobalRef,
}

impl Java {
    fn call(
        &self,
        call: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()>,
    ) -> Result<(), String> {
        let failed = || "the app did not take what the Host told it".to_owned();
        // For good: the Host's threads live as long as the process. A thread of
        // Java's is attached already.
        let mut env = self
            .vm
            .attach_current_thread_permanently()
            .map_err(|_| failed())?;
        // A frame of its own, for a thread that never returns to Java would
        // keep every reference it made.
        let done = env.with_local_frame(4, |env| call(env, self.callbacks.as_obj()));
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        done.map_err(|_| failed())
    }

    /// `command`, which answers nothing when the app took it, or else why not,
    /// in words a person reads (#565).
    fn call_command(&self, text: &str) -> Result<(), String> {
        let mut refused = String::new();
        self.call(|env, callbacks| {
            let text = env.new_string(text)?;
            let answer = env
                .call_method(
                    callbacks,
                    "command",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&text)],
                )?
                .l()?;
            refused = env.get_string(&JString::from(answer))?.into();
            Ok(())
        })?;
        if refused.is_empty() {
            Ok(())
        } else {
            Err(refused)
        }
    }

    fn call_text(&self, method: &str, text: &str) -> Result<(), String> {
        self.call(|env, callbacks| {
            let text = env.new_string(text)?;
            env.call_method(
                callbacks,
                method,
                "(Ljava/lang/String;)V",
                &[JValue::Object(&text)],
            )?;
            Ok(())
        })
    }
}

impl Callbacks for Java {
    fn since_boot(&self) -> Option<i64> {
        let mut read = None;
        self.call(|env, callbacks| {
            read = Some(env.call_method(callbacks, "sinceBoot", "()J", &[])?.j()?);
            Ok(())
        })
        .ok()?;
        read
    }

    fn command(&self, json: &str) -> Result<(), String> {
        self.call_command(json)
    }

    fn published(&self, revision: u64) {
        let revision = jlong::try_from(revision).unwrap_or(jlong::MAX);
        let told = self.call(|env, callbacks| {
            env.call_method(callbacks, "published", "(J)V", &[JValue::Long(revision)])?;
            Ok(())
        });
        if let Err(error) = told {
            tracing::warn!(%error, "nobody took the Snapshot");
        }
    }

    fn revised(&self, answer: &str) {
        if let Err(error) = self.call_text("revised", answer) {
            tracing::debug!(%error, "nobody took the revised Answer");
        }
    }
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// The one line this crate writes to Android's log: the Host could not start,
/// so there may be no log of its own to read.
fn say_it_could_not_start(why: &str) {
    const ERROR: c_int = 6;
    let why = if why.contains("://") { "" } else { why };
    let Ok(line) = CString::new(format!("the Host could not start: {why}")) else {
        return;
    };
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { __android_log_write(ERROR, c"streamingapp".as_ptr(), line.as_ptr()) };
}

fn read(env: &mut JNIEnv, text: &JString) -> Option<String> {
    env.get_string(text).ok().map(Into::into)
}

/// A Java string, or null where the VM could not make one.
fn write(env: &mut JNIEnv, text: &str) -> jstring {
    env.new_string(text)
        .map_or(std::ptr::null_mut(), JString::into_raw)
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_start<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    config: JString<'local>,
    callbacks: JObject<'local>,
) -> jstring {
    let said = guarded(
        || Err("the Host stopped unexpectedly while starting".to_owned()),
        || {
            let unread = |_| "the app's call could not be read".to_owned();
            let config = read(&mut env, &config).ok_or("the app's call could not be read")?;
            let java = Java {
                vm: env.get_java_vm().map_err(unread)?,
                callbacks: env.new_global_ref(callbacks).map_err(unread)?,
            };
            BRIDGE.start(&config, Arc::new(java))
        },
    );
    let why = said.err().unwrap_or_default();
    if !why.is_empty() {
        say_it_could_not_start(&why);
    }
    write(&mut env, &why)
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_dispatch<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    envelope: JString<'local>,
) -> jstring {
    let answer = guarded(
        || {
            refusal(&ActionError::Playback {
                detail: "the Host stopped unexpectedly".to_owned(),
            })
        },
        // An envelope that cannot be read is one that does not parse.
        || BRIDGE.dispatch(&read(&mut env, &envelope).unwrap_or_default()),
    );
    write(&mut env, &answer)
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_snapshot<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let snapshot = guarded(String::new, || BRIDGE.snapshot());
    write(&mut env, &snapshot)
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_report<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    observation: JString<'local>,
) {
    guarded(
        || (),
        || {
            if let Some(observation) = read(&mut env, &observation) {
                BRIDGE.report(&observation);
            }
        },
    );
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_cameBack<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jboolean {
    // Where it cannot be told, nothing drawn before is shown again.
    guarded(|| true, || BRIDGE.came_back()).into()
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_left<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    guarded(|| (), || BRIDGE.left());
}

#[no_mangle]
pub extern "system" fn Java_dev_streamingapp_tv_HostBridge_shutdown<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    guarded(|| (), || BRIDGE.shutdown());
}
