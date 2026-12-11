//! Between ArkTS and the core: the module ArkTS imports, a call into the core by number, and the core's calls
//! on the host handed to ArkTS on its own thread.
//!
//! The core calls the host from its own threads, and ArkTS can be reached only on its one thread. A host call
//! that answers nothing (`changed`, `note`, `hearing`...) is queued for that thread and returns at once, as the
//! core asks of them: they must return quickly and never call back into the desk where they were called. One that
//! answers waits for ArkTS's answer, or is run at once when it was made on ArkTS's thread. The ones that may block
//! or are called while the desk waits (the microphone, the speaker, the vault) never reach ArkTS (`native`).

use crate::napi::*;
use std::ffi::{CStr, c_char, c_void};
use std::mem::ManuallyDrop;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread::ThreadId;
use uniffi::{RustBuffer, RustCallStatus, RustCallStatusCode};

/// What crosses between ArkTS and the C layer: a number, a buffer of bytes, or nothing.
pub(crate) enum Val {
    Void,
    Num(f64),
    Buf(Vec<u8>),
}

impl Val {
    pub(crate) fn num(&self) -> f64 {
        match self {
            Val::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub(crate) fn into_vec(self) -> Vec<u8> {
        match self {
            Val::Buf(v) => v,
            _ => Vec::new(),
        }
    }
}

pub(crate) fn args_f64(a: &[Val], i: usize) -> f64 {
    a.get(i).map(Val::num).unwrap_or(0.0)
}
pub(crate) fn args_u64(a: &[Val], i: usize) -> u64 {
    args_f64(a, i) as u64
}
pub(crate) fn args_buf(a: &mut [Val], i: usize) -> RustBuffer {
    match a.get_mut(i).map(|v| std::mem::replace(v, Val::Void)) {
        Some(Val::Buf(v)) => RustBuffer::from_vec(v),
        _ => RustBuffer::new(),
    }
}

/// A host object the core holds is ArkTS's for the app's life: cloning it is the same handle, freeing it nothing.
pub(crate) extern "C" fn foreign_free(_handle: u64) {}
pub(crate) extern "C" fn foreign_clone(handle: u64) -> u64 {
    handle
}

/// What ArkTS answered a host call with: a value, or a failure in UniFFI's terms (its code and bytes).
enum Out {
    Value(Val),
    Failed(i8, Vec<u8>),
}

struct Job {
    cb: u32,
    args: Vec<Val>,
    reply: Option<mpsc::SyncSender<Out>>,
}

/// ArkTS's side, once it has said where host calls go.
struct Host {
    env: napi_env,
    dispatch: napi_ref,
    queue: napi_threadsafe_function,
    thread: ThreadId,
}
// The env and the reference are only used on ArkTS's thread (checked by `thread`); the queue may be used anywhere.
unsafe impl Send for Host {}
unsafe impl Sync for Host {}

static HOST: OnceLock<Host> = OnceLock::new();

pub(crate) fn callback_void(cb: u32, args: Vec<Val>) {
    let Some(host) = HOST.get() else { return };
    let job = Box::into_raw(Box::new(Job {
        cb,
        args,
        reply: None,
    }));
    unsafe {
        if napi_call_threadsafe_function(host.queue, job as *mut c_void, TSFN_NONBLOCKING)
            != NAPI_OK
        {
            drop(Box::from_raw(job));
        }
    }
}

pub(crate) fn callback_returning(
    cb: u32,
    args: Vec<Val>,
    status: &mut RustCallStatus,
) -> Option<Val> {
    let out = match HOST.get() {
        None => Out::Failed(2, b"the app has not started its side".to_vec()),
        Some(host) if std::thread::current().id() == host.thread => unsafe {
            let mut f = null_mut();
            napi_get_reference_value(host.env, host.dispatch, &mut f);
            invoke(host.env, f, cb, args)
        },
        Some(host) => {
            let (tx, rx) = mpsc::sync_channel(1);
            let job = Box::into_raw(Box::new(Job {
                cb,
                args,
                reply: Some(tx),
            }));
            unsafe {
                if napi_call_threadsafe_function(host.queue, job as *mut c_void, TSFN_NONBLOCKING)
                    != NAPI_OK
                {
                    drop(Box::from_raw(job));
                }
            }
            rx.recv()
                .unwrap_or(Out::Failed(2, b"the app did not answer".to_vec()))
        }
    };
    match out {
        Out::Value(v) => Some(v),
        Out::Failed(code, bytes) => {
            status.code = if code == 1 {
                RustCallStatusCode::Error
            } else {
                RustCallStatusCode::UnexpectedError
            };
            status.error_buf = ManuallyDrop::new(RustBuffer::from_vec(bytes));
            None
        }
    }
}

/// On ArkTS's thread: a queued host call.
unsafe extern "C" fn run_job(
    env: napi_env,
    f: napi_value,
    _context: *mut c_void,
    data: *mut c_void,
) {
    let job = unsafe { Box::from_raw(data as *mut Job) };
    if env.is_null() {
        return;
    }
    let out = unsafe { invoke(env, f, job.cb, job.args) };
    if let Some(reply) = job.reply {
        reply.send(out).ok();
    }
}

/// Call ArkTS's `dispatch(cb, args)` and read its `{code, value}`.
unsafe fn invoke(env: napi_env, f: napi_value, cb: u32, args: Vec<Val>) -> Out {
    unsafe {
        let mut argv = [null_mut(); 2];
        napi_create_double(env, cb as f64, &mut argv[0]);
        argv[1] = to_js_array(env, args);
        let mut global = null_mut();
        napi_get_global(env, &mut global);
        let mut result = null_mut();
        let status = napi_call_function(env, global, f, 2, argv.as_ptr(), &mut result);
        let mut pending = false;
        napi_is_exception_pending(env, &mut pending);
        if pending {
            let mut e = null_mut();
            napi_get_and_clear_last_exception(env, &mut e);
            return Out::Failed(2, b"the app threw".to_vec());
        }
        if status != NAPI_OK {
            return Out::Failed(2, b"the app could not be called".to_vec());
        }
        let (code, value) = read_result(env, result);
        if code == 0 {
            Out::Value(value)
        } else {
            Out::Failed(code as i8, value.into_vec())
        }
    }
}

unsafe fn read_result(env: napi_env, obj: napi_value) -> (i32, Val) {
    unsafe {
        let mut code = null_mut();
        let mut value = null_mut();
        napi_get_named_property(env, obj, c"code".as_ptr(), &mut code);
        napi_get_named_property(env, obj, c"value".as_ptr(), &mut value);
        let mut c = 0.0;
        napi_get_value_double(env, code, &mut c);
        (c as i32, from_js(env, value))
    }
}

unsafe fn from_js(env: napi_env, v: napi_value) -> Val {
    unsafe {
        let mut kind = 0;
        napi_typeof(env, v, &mut kind);
        if kind == NAPI_NUMBER {
            let mut n = 0.0;
            napi_get_value_double(env, v, &mut n);
            return Val::Num(n);
        }
        if kind == NAPI_BOOLEAN {
            let mut b = false;
            napi_get_value_bool(env, v, &mut b);
            return Val::Num(if b { 1.0 } else { 0.0 });
        }
        let mut is_buf = false;
        napi_is_arraybuffer(env, v, &mut is_buf);
        if is_buf {
            let mut data = null_mut();
            let mut len = 0usize;
            napi_get_arraybuffer_info(env, v, &mut data, &mut len);
            let bytes = if len == 0 || data.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(data as *const u8, len).to_vec()
            };
            return Val::Buf(bytes);
        }
        Val::Void
    }
}

unsafe fn to_js(env: napi_env, v: Val) -> napi_value {
    unsafe {
        let mut out = null_mut();
        match v {
            Val::Void => {
                napi_get_undefined(env, &mut out);
            }
            Val::Num(n) => {
                napi_create_double(env, n, &mut out);
            }
            Val::Buf(bytes) => {
                let mut data = null_mut();
                napi_create_arraybuffer(env, bytes.len(), &mut data, &mut out);
                if !bytes.is_empty() && !data.is_null() {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), data as *mut u8, bytes.len());
                }
            }
        }
        out
    }
}

unsafe fn to_js_array(env: napi_env, vals: Vec<Val>) -> napi_value {
    unsafe {
        let mut arr = null_mut();
        napi_create_array_with_length(env, vals.len(), &mut arr);
        for (i, v) in vals.into_iter().enumerate() {
            napi_set_element(env, arr, i as u32, to_js(env, v));
        }
        arr
    }
}

unsafe fn args<const N: usize>(env: napi_env, info: napi_callback_info) -> [napi_value; N] {
    let mut argv = [null_mut(); N];
    let mut argc = N;
    unsafe {
        napi_get_cb_info(
            env,
            info,
            &mut argc,
            argv.as_mut_ptr(),
            null_mut(),
            null_mut(),
        )
    };
    argv
}

unsafe fn undefined(env: napi_env) -> napi_value {
    let mut out = null_mut();
    unsafe { napi_get_undefined(env, &mut out) };
    out
}

/// Call the core's C function `id`: its value, or its failure's code and bytes.
fn call_core(id: u32, vals: &mut [Val]) -> (i8, Val) {
    let mut status = RustCallStatus::default();
    let value = unsafe { crate::ffi::call(id, vals, &mut status) };
    let code = status.code as i8;
    if code == 0 {
        (0, value)
    } else {
        (
            code,
            Val::Buf(unsafe { ManuallyDrop::take(&mut status.error_buf) }.destroy_into_vec()),
        )
    }
}

/// The arguments ArkTS gave a call: its number, and what it is called with.
unsafe fn call_args(env: napi_env, info: napi_callback_info) -> (u32, Vec<Val>) {
    unsafe {
        let [id, list] = args::<2>(env, info);
        let mut n = 0.0;
        napi_get_value_double(env, id, &mut n);
        let mut len = 0u32;
        napi_get_array_length(env, list, &mut len);
        let mut vals = Vec::with_capacity(len as usize);
        for i in 0..len {
            let mut e = null_mut();
            napi_get_element(env, list, i, &mut e);
            vals.push(from_js(env, e));
        }
        (n as u32, vals)
    }
}

/// `{code, value}`, as ArkTS reads a call's end.
unsafe fn call_result(env: napi_env, code: i8, value: Val) -> napi_value {
    unsafe {
        let mut obj = null_mut();
        napi_create_object(env, &mut obj);
        let mut c = null_mut();
        napi_create_double(env, code as f64, &mut c);
        napi_set_named_property(env, obj, c"code".as_ptr(), c);
        napi_set_named_property(env, obj, c"value".as_ptr(), to_js(env, value));
        obj
    }
}

/// `call(id, args): CallResult`: the core's C function `id`, on ArkTS's thread.
unsafe extern "C" fn js_call(env: napi_env, info: napi_callback_info) -> napi_value {
    unsafe {
        let (id, mut vals) = call_args(env, info);
        let (code, value) = call_core(id, &mut vals);
        call_result(env, code, value)
    }
}

/// A call made on a worker thread, for one that may wait on his computer.
struct AsyncCall {
    id: u32,
    args: Vec<Val>,
    out: Option<(i8, Val)>,
    deferred: napi_deferred,
    work: napi_async_work,
}

unsafe extern "C" fn async_execute(_env: napi_env, data: *mut c_void) {
    let call = unsafe { &mut *(data as *mut AsyncCall) };
    call.out = Some(call_core(call.id, &mut call.args));
}

unsafe extern "C" fn async_complete(env: napi_env, _status: napi_status, data: *mut c_void) {
    unsafe {
        let call = Box::from_raw(data as *mut AsyncCall);
        let (code, value) = call
            .out
            .unwrap_or((2, Val::Buf(b"the call did not run".to_vec())));
        napi_resolve_deferred(env, call.deferred, call_result(env, code, value));
        napi_delete_async_work(env, call.work);
    }
}

/// `callAsync(id, args): Promise<CallResult>`: the same, off ArkTS's thread.
unsafe extern "C" fn js_call_async(env: napi_env, info: napi_callback_info) -> napi_value {
    unsafe {
        let (id, args) = call_args(env, info);
        let mut promise = null_mut();
        let mut deferred = null_mut();
        napi_create_promise(env, &mut deferred, &mut promise);
        let call = Box::into_raw(Box::new(AsyncCall {
            id,
            args,
            out: None,
            deferred,
            work: null_mut(),
        }));
        let mut name = null_mut();
        napi_create_string_utf8(env, c"airband call".as_ptr(), usize::MAX, &mut name);
        napi_create_async_work(
            env,
            null_mut(),
            name,
            async_execute,
            async_complete,
            call as *mut c_void,
            &mut (*call).work,
        );
        napi_queue_async_work(env, (*call).work);
        promise
    }
}

/// `init(dispatch)`: where the core's calls on the host go. Once; the vtables are handed to the core then.
unsafe extern "C" fn js_init(env: napi_env, info: napi_callback_info) -> napi_value {
    unsafe {
        let [f] = args::<1>(env, info);
        if HOST.get().is_none() {
            let mut dispatch = null_mut();
            napi_create_reference(env, f, 1, &mut dispatch);
            let mut name = null_mut();
            napi_create_string_utf8(env, c"airband".as_ptr(), usize::MAX, &mut name);
            let mut queue = null_mut();
            napi_create_threadsafe_function(
                env,
                f,
                null_mut(),
                name,
                0,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                run_job,
                &mut queue,
            );
            napi_unref_threadsafe_function(env, queue);
            if HOST
                .set(Host {
                    env,
                    dispatch,
                    queue,
                    thread: std::thread::current().id(),
                })
                .is_ok()
            {
                crate::ffi::register_vtables();
            }
        }
        undefined(env)
    }
}

/// `setWatching(on)`: whether the chat is in front of him, for the core's `watching` (asked from its threads).
unsafe extern "C" fn js_set_watching(env: napi_env, info: napi_callback_info) -> napi_value {
    unsafe {
        let [v] = args::<1>(env, info);
        let mut b = false;
        napi_get_value_bool(env, v, &mut b);
        crate::native::set_watching(b);
        undefined(env)
    }
}

/// `nativeVault(): number`: a handle to the vault this library keeps (HarmonyOS's asset store), for `VaultRust`.
unsafe extern "C" fn js_native_vault(env: napi_env, _info: napi_callback_info) -> napi_value {
    unsafe { to_js(env, Val::Num(crate::native::vault_handle() as f64)) }
}

/// `stopPlaying()`: what the speaker has queued is dropped, and anything waiting on it goes on.
unsafe extern "C" fn js_stop_playing(env: napi_env, _info: napi_callback_info) -> napi_value {
    crate::native::stop_playing();
    unsafe { undefined(env) }
}

unsafe extern "C" fn js_mic_start_failure(env: napi_env, _info: napi_callback_info) -> napi_value {
    let failure = crate::native::mic_start_failure();
    let mut value = null_mut();
    unsafe { napi_create_string_utf8(env, failure.as_ptr().cast(), failure.len(), &mut value); }
    value
}

/// `stopRecording()`: the microphone stops, as the core asks when a tap closes it or he cancels.
unsafe extern "C" fn js_stop_recording(env: napi_env, _info: napi_callback_info) -> napi_value {
    crate::native::stop_recording();
    unsafe { undefined(env) }
}

/// `log(line)`: a line in the system's log, under airband.
unsafe extern "C" fn js_log(env: napi_env, info: napi_callback_info) -> napi_value {
    unsafe {
        let [v] = args::<1>(env, info);
        let mut len = 0usize;
        napi_get_value_string_utf8(env, v, null_mut(), 0, &mut len);
        let mut buf = vec![0u8; len + 1];
        napi_get_value_string_utf8(env, v, buf.as_mut_ptr() as *mut c_char, buf.len(), &mut len);
        buf.truncate(len);
        crate::native::log(&String::from_utf8_lossy(&buf));
        undefined(env)
    }
}

unsafe extern "C" fn register(env: napi_env, exports: napi_value) -> napi_value {
    let functions: [(&CStr, napi_callback); 9] = [
        (c"call", js_call),
        (c"callAsync", js_call_async),
        (c"init", js_init),
        (c"setWatching", js_set_watching),
        (c"nativeVault", js_native_vault),
        (c"stopPlaying", js_stop_playing),
        (c"stopRecording", js_stop_recording),
        (c"micStartFailure", js_mic_start_failure),
        (c"log", js_log),
    ];
    for (name, f) in functions {
        unsafe {
            let mut v = null_mut();
            napi_create_function(env, name.as_ptr(), usize::MAX, f, null_mut(), &mut v);
            napi_set_named_property(env, exports, name.as_ptr(), v);
        }
    }
    exports
}

static mut MODULE: napi_module = napi_module {
    nm_version: 1,
    nm_flags: 0,
    nm_filename: null_mut(),
    nm_register_func: register,
    nm_modname: c"airband_ohos".as_ptr() as *const c_char,
    nm_priv: null_mut(),
    reserved: [null_mut(); 4],
};

/// Run as the library is loaded: the module is registered under the name ArkTS imports it by.
extern "C" fn load() {
    unsafe { napi_module_register(&raw mut MODULE) };
}

#[used]
#[unsafe(link_section = ".init_array")]
static LOAD: extern "C" fn() = load;
