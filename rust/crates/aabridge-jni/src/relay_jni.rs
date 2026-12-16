//! JNI bridge for Spare-Phone Wireless Relay host & discovery (`aa_proto::relay`).

use std::collections::HashMap;
use std::ptr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use aa_proto::relay::{
    discover_relay_host, RelayHost, RelayHostCallbacks, RELAY_TCP_PORT, RELAY_UDP_PORT,
};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use log::error;
use serde::Serialize;

use crate::jni_util::{
    attach_and_call, catch_or, jstr_to_string, jstr_to_string_or_empty, make_jstring_arg,
    opt_string_to_jstr, to_jboolean,
};

static RELAY_NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);
static RELAY_HOSTS: OnceLock<Mutex<HashMap<i64, Arc<RelayHost>>>> = OnceLock::new();

fn relay_registry() -> &'static Mutex<HashMap<i64, Arc<RelayHost>>> {
    RELAY_HOSTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn insert_relay_host(host: Arc<RelayHost>) -> i64 {
    let handle = RELAY_NEXT_HANDLE.fetch_add(1, Ordering::SeqCst);
    relay_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(handle, host);
    handle
}

fn get_relay_host(handle: i64) -> Option<Arc<RelayHost>> {
    relay_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&handle)
        .cloned()
}

fn remove_relay_host(handle: i64) -> Option<Arc<RelayHost>> {
    relay_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&handle)
}

struct JniRelayCallbacks {
    vm: JavaVM,
    callback: GlobalRef,
}

impl RelayHostCallbacks for JniRelayCallbacks {
    fn log(&self, line: &str) {
        attach_and_call(&self.vm, (), |env| {
            let s = make_jstring_arg(env, Some(line))?;
            env.call_method(
                self.callback.as_obj(),
                "onLog",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&s)],
            )?;
            Ok(())
        });
    }

    fn is_aa_server_running(&self) -> bool {
        attach_and_call(&self.vm, false, |env| {
            let v = env
                .call_method(self.callback.as_obj(), "isAaServerRunning", "()Z", &[])?
                .z()?;
            Ok(v)
        })
    }

    fn on_needs_aa_server(&self) {
        attach_and_call(&self.vm, (), |env| {
            env.call_method(self.callback.as_obj(), "onNeedsAaServer", "()V", &[])?;
            Ok(())
        });
    }

    fn on_client_connected(&self, peer: &str) {
        attach_and_call(&self.vm, (), |env| {
            let s = make_jstring_arg(env, Some(peer))?;
            env.call_method(
                self.callback.as_obj(),
                "onClientConnected",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&s)],
            )?;
            Ok(())
        });
    }

    fn on_client_disconnected(&self, peer: &str) {
        attach_and_call(&self.vm, (), |env| {
            let s = make_jstring_arg(env, Some(peer))?;
            env.call_method(
                self.callback.as_obj(),
                "onClientDisconnected",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&s)],
            )?;
            Ok(())
        });
    }

    fn on_bad_pin(&self, peer: &str) {
        attach_and_call(&self.vm, (), |env| {
            let s = make_jstring_arg(env, Some(peer))?;
            env.call_method(
                self.callback.as_obj(),
                "onBadPin",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&s)],
            )?;
            Ok(())
        });
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RelayHostInfoDto {
    ip: String,
    port: u16,
    aa_ready: bool,
    name: String,
}

#[no_mangle]
pub extern "system" fn Java_dev_caraalink_nativebridge_NativeBridge_relayHostStart<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    pin: JString<'local>,
    device_name: JString<'local>,
    callback: JObject<'local>,
) -> jlong {
    catch_or(0, || {
        if callback.is_null() {
            error!("relayHostStart called with null callback");
            return 0;
        }
        let Ok(vm) = env.get_java_vm() else {
            return 0;
        };
        let Ok(global_cb) = env.new_global_ref(&callback) else {
            return 0;
        };
        let pin_str = jstr_to_string_or_empty(&mut env, &pin);
        let name_str = jstr_to_string_or_empty(&mut env, &device_name);
        if pin_str.trim().is_empty() {
            error!("relayHostStart: empty PIN");
            return 0;
        }
        let cb = Arc::new(JniRelayCallbacks {
            vm,
            callback: global_cb,
        });
        match RelayHost::start(&pin_str, name_str, RELAY_TCP_PORT, RELAY_UDP_PORT, 5277, cb) {
            Ok(host) => insert_relay_host(host),
            Err(e) => {
                error!("relayHostStart failed: {e}");
                0
            }
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_caraalink_nativebridge_NativeBridge_relayHostStop<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    catch_or((), || {
        if let Some(host) = get_relay_host(handle) {
            host.stop();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_caraalink_nativebridge_NativeBridge_relayHostDestroy<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    catch_or((), || {
        if let Some(host) = remove_relay_host(handle) {
            host.stop();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_caraalink_nativebridge_NativeBridge_relayHostIsClientConnected<
    'local,
>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> jboolean {
    catch_or(0, || {
        to_jboolean(get_relay_host(handle).is_some_and(|h| h.is_client_connected()))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_caraalink_nativebridge_NativeBridge_relayDiscoverHostJson<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    gateway_hint: JString<'local>,
    saved_ip: JString<'local>,
    timeout_ms: jlong,
) -> jstring {
    catch_or(ptr::null_mut(), || {
        let gw = jstr_to_string(&mut env, &gateway_hint);
        let saved = jstr_to_string(&mut env, &saved_ip);
        let info = discover_relay_host(
            gw.as_deref(),
            saved.as_deref(),
            RELAY_UDP_PORT,
            timeout_ms.max(200) as u64,
        );
        let json = info.and_then(|i| {
            let dto = RelayHostInfoDto {
                ip: i.ip,
                port: i.port,
                aa_ready: i.aa_ready,
                name: i.name,
            };
            serde_json::to_string(&dto).ok()
        });
        opt_string_to_jstr(&mut env, json.as_deref())
    })
}
