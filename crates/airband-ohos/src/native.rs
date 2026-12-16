//! The host calls answered in Rust, never in ArkTS: the core makes them from its own threads and waits on them
//! (the speaker until a reading has been heard, the microphone until there is sound, the vault while it reads his
//! keys), and ArkTS's one thread may at that moment be waiting on the desk. HarmonyOS gives each a C API: OHAudio
//! for sound, the asset store (its keychain) for secrets.

use airband_radio::{SecretPlace, SecretRead, Vault};
use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use uniffi::{RustBuffer, RustCallStatus};

// ---- the system's log

#[link(name = "hilog_ndk.z")]
unsafe extern "C" {
    fn OH_LOG_Print(
        kind: i32,
        level: i32,
        domain: u32,
        tag: *const c_char,
        fmt: *const c_char,
        ...
    ) -> i32;
}

pub(crate) fn log(line: &str) {
    let line = CString::new(line.replace('\0', " ")).unwrap_or_default();
    // the app's log (LOG_APP), at INFO, in the app's own domain
    unsafe {
        OH_LOG_Print(
            0,
            4,
            0xA1B0,
            c"airband".as_ptr(),
            c"%{public}s".as_ptr(),
            line.as_ptr(),
        )
    };
}

// ---- whether the chat is in front of him

static WATCHING: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_watching(on: bool) {
    WATCHING.store(on, Ordering::Relaxed);
}

pub(crate) extern "C" fn desk_host_watching(_h: u64, out: *mut i8, _status: *mut RustCallStatus) {
    unsafe { *out = WATCHING.load(Ordering::Relaxed) as i8 };
}

// ---- the vault: HarmonyOS's asset store

#[repr(C)]
#[derive(Clone, Copy)]
struct AssetBlob {
    size: u32,
    data: *mut u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
union AssetValue {
    boolean: bool,
    u32: u32,
    blob: AssetBlob,
}
#[repr(C)]
struct AssetAttr {
    tag: u32,
    value: AssetValue,
}
#[repr(C)]
struct AssetResult {
    count: u32,
    attrs: *mut AssetAttr,
}
#[repr(C)]
struct AssetResultSet {
    count: u32,
    results: *mut AssetResult,
}

#[allow(dead_code)]
const TYPE_BOOL: u32 = 1 << 28;
const TYPE_NUMBER: u32 = 2 << 28;
const TYPE_BYTES: u32 = 3 << 28;
const TAG_SECRET: u32 = TYPE_BYTES | 0x01;
const TAG_ALIAS: u32 = TYPE_BYTES | 0x02;
const TAG_ACCESSIBILITY: u32 = TYPE_NUMBER | 0x03;
const TAG_SYNC_TYPE: u32 = TYPE_NUMBER | 0x10;
const TAG_RETURN_TYPE: u32 = TYPE_NUMBER | 0x40;
const TAG_CONFLICT_RESOLUTION: u32 = TYPE_NUMBER | 0x44;
const ACCESSIBILITY_FIRST_UNLOCKED: u32 = 1;
const SYNC_NEVER: u32 = 0;
const RETURN_ALL: u32 = 0;
const CONFLICT_OVERWRITE: u32 = 0;
const ASSET_SUCCESS: i32 = 0;
const ASSET_NOT_FOUND: i32 = 24000002;

#[link(name = "asset_ndk.z")]
unsafe extern "C" {
    fn OH_Asset_Add(attributes: *const AssetAttr, count: u32) -> i32;
    fn OH_Asset_Remove(query: *const AssetAttr, count: u32) -> i32;
    fn OH_Asset_Query(query: *const AssetAttr, count: u32, result: *mut AssetResultSet) -> i32;
    fn OH_Asset_ParseAttr(result: *const AssetResult, tag: u32) -> *mut AssetAttr;
    fn OH_Asset_FreeResultSet(result: *mut AssetResultSet);
}

fn bytes_attr(tag: u32, b: &mut [u8]) -> AssetAttr {
    AssetAttr {
        tag,
        value: AssetValue {
            blob: AssetBlob {
                size: b.len() as u32,
                data: b.as_mut_ptr(),
            },
        },
    }
}
fn number_attr(tag: u32, n: u32) -> AssetAttr {
    AssetAttr {
        tag,
        value: AssetValue { u32: n },
    }
}

/// Where secrets are kept on this phone: each under its place and name, readable once the phone has been unlocked
/// since it started, never synced or backed up, and gone with the app.
struct AssetVault;

impl AssetVault {
    fn alias(place: SecretPlace, name: &str) -> Vec<u8> {
        let place = match place {
            SecretPlace::Shared => "shared",
            SecretPlace::AppOnly => "app",
        };
        format!("{place}/{name}").into_bytes()
    }
}

impl Vault for AssetVault {
    fn read(&self, place: SecretPlace, name: String) -> SecretRead {
        let mut alias = Self::alias(place, &name);
        let query = [
            bytes_attr(TAG_ALIAS, &mut alias),
            number_attr(TAG_RETURN_TYPE, RETURN_ALL),
        ];
        let mut set = AssetResultSet {
            count: 0,
            results: null_mut(),
        };
        let status = unsafe { OH_Asset_Query(query.as_ptr(), query.len() as u32, &mut set) };
        if status == ASSET_NOT_FOUND {
            return SecretRead::Nothing;
        }
        if status != ASSET_SUCCESS {
            return SecretRead::Failed { status };
        }
        let read = unsafe {
            if set.count == 0 || set.results.is_null() {
                SecretRead::Nothing
            } else {
                let secret = OH_Asset_ParseAttr(set.results, TAG_SECRET);
                if secret.is_null() {
                    SecretRead::Nothing
                } else {
                    let blob = (*secret).value.blob;
                    SecretRead::Found {
                        bytes: std::slice::from_raw_parts(blob.data, blob.size as usize).to_vec(),
                    }
                }
            }
        };
        unsafe { OH_Asset_FreeResultSet(&mut set) };
        read
    }

    fn write(&self, place: SecretPlace, name: String, mut bytes: Vec<u8>) -> bool {
        let mut alias = Self::alias(place, &name);
        // added over what is there in one step, so a failed write leaves what was kept
        let attrs = [
            bytes_attr(TAG_ALIAS, &mut alias),
            bytes_attr(TAG_SECRET, &mut bytes),
            number_attr(TAG_ACCESSIBILITY, ACCESSIBILITY_FIRST_UNLOCKED),
            number_attr(TAG_SYNC_TYPE, SYNC_NEVER),
            // IS_PERSISTENT is left out: its mere presence, even false, asks for
            // STORE_PERSISTENT_DATA, and the add is refused (201) without it
            number_attr(TAG_CONFLICT_RESOLUTION, CONFLICT_OVERWRITE),
        ];
        let status = unsafe { OH_Asset_Add(attrs.as_ptr(), attrs.len() as u32) };
        if status != ASSET_SUCCESS {
            log(&format!("the vault could not keep {name}: {status}"));
        }
        status == ASSET_SUCCESS
    }

    fn delete(&self, place: SecretPlace, name: String) -> bool {
        let mut alias = Self::alias(place, &name);
        let query = [bytes_attr(TAG_ALIAS, &mut alias)];
        let status = unsafe { OH_Asset_Remove(query.as_ptr(), query.len() as u32) };
        status == ASSET_SUCCESS || status == ASSET_NOT_FOUND
    }
}

/// A new handle to the vault, as UniFFI hands a Rust object implementing a host trait across: the receiver owns it.
pub(crate) fn vault_handle() -> u64 {
    let vault: Arc<dyn Vault> = Arc::new(AssetVault);
    <Arc<dyn Vault> as uniffi::Lower<airband_radio::UniFfiTag>>::lower(vault).as_raw()
}

pub(crate) extern "C" fn desk_host_vault(_h: u64, out: *mut u64, _status: *mut RustCallStatus) {
    unsafe { *out = vault_handle() };
}

// ---- sound: OHAudio

type Builder = c_void;
type Stream = c_void;

#[repr(C)]
struct RendererCallbacks {
    on_write_data: extern "C" fn(*mut Stream, *mut c_void, *mut c_void, i32) -> i32,
    on_stream_event: extern "C" fn(*mut Stream, *mut c_void, i32) -> i32,
    on_interrupt_event: extern "C" fn(*mut Stream, *mut c_void, i32, i32) -> i32,
    on_error: extern "C" fn(*mut Stream, *mut c_void, i32) -> i32,
}
#[repr(C)]
struct CapturerCallbacks {
    on_read_data: extern "C" fn(*mut Stream, *mut c_void, *mut c_void, i32) -> i32,
    on_stream_event: extern "C" fn(*mut Stream, *mut c_void, i32) -> i32,
    on_interrupt_event: extern "C" fn(*mut Stream, *mut c_void, i32, i32) -> i32,
    on_error: extern "C" fn(*mut Stream, *mut c_void, i32) -> i32,
}

const STREAM_RENDERER: i32 = 1;
const STREAM_CAPTURER: i32 = 2;
const SAMPLE_S16LE: i32 = 1;
const ENCODING_RAW: i32 = 0;
const USAGE_VOICE_ASSISTANT: i32 = 3;
const SOURCE_VOICE_RECOGNITION: i32 = 1;
const AUDIO_OK: i32 = 0;

#[link(name = "ohaudio")]
unsafe extern "C" {
    fn OH_AudioStreamBuilder_Create(builder: *mut *mut Builder, kind: i32) -> i32;
    fn OH_AudioStreamBuilder_Destroy(builder: *mut Builder) -> i32;
    fn OH_AudioStreamBuilder_SetSamplingRate(builder: *mut Builder, rate: i32) -> i32;
    fn OH_AudioStreamBuilder_SetChannelCount(builder: *mut Builder, count: i32) -> i32;
    fn OH_AudioStreamBuilder_SetSampleFormat(builder: *mut Builder, format: i32) -> i32;
    fn OH_AudioStreamBuilder_SetEncodingType(builder: *mut Builder, encoding: i32) -> i32;
    fn OH_AudioStreamBuilder_SetRendererInfo(builder: *mut Builder, usage: i32) -> i32;
    fn OH_AudioStreamBuilder_SetCapturerInfo(builder: *mut Builder, source: i32) -> i32;
    fn OH_AudioStreamBuilder_SetRendererCallback(
        builder: *mut Builder,
        callbacks: RendererCallbacks,
        user: *mut c_void,
    ) -> i32;
    fn OH_AudioStreamBuilder_SetCapturerCallback(
        builder: *mut Builder,
        callbacks: CapturerCallbacks,
        user: *mut c_void,
    ) -> i32;
    fn OH_AudioStreamBuilder_GenerateRenderer(
        builder: *mut Builder,
        renderer: *mut *mut Stream,
    ) -> i32;
    fn OH_AudioStreamBuilder_GenerateCapturer(
        builder: *mut Builder,
        capturer: *mut *mut Stream,
    ) -> i32;
    fn OH_AudioRenderer_Start(renderer: *mut Stream) -> i32;
    fn OH_AudioRenderer_Stop(renderer: *mut Stream) -> i32;
    fn OH_AudioRenderer_Release(renderer: *mut Stream) -> i32;
    fn OH_AudioCapturer_Start(capturer: *mut Stream) -> i32;
    fn OH_AudioCapturer_Stop(capturer: *mut Stream) -> i32;
    fn OH_AudioCapturer_Release(capturer: *mut Stream) -> i32;
}

extern "C" fn on_event(_s: *mut Stream, _u: *mut c_void, _e: i32) -> i32 {
    0
}
extern "C" fn on_interrupt(_s: *mut Stream, _u: *mut c_void, _t: i32, _h: i32) -> i32 {
    0
}

/// A stream the system made, kept as its address so it can be held across threads.
#[derive(Clone, Copy)]
struct StreamPtr(usize);

/// Make a stream of 16-bit mono PCM at `rate`. Nothing when the system will not.
unsafe fn stream(kind: i32, rate: u32, set: impl FnOnce(*mut Builder) -> i32) -> Option<StreamPtr> {
    unsafe {
        let mut b = null_mut();
        if OH_AudioStreamBuilder_Create(&mut b, kind) != AUDIO_OK {
            return None;
        }
        OH_AudioStreamBuilder_SetSamplingRate(b, rate as i32);
        OH_AudioStreamBuilder_SetChannelCount(b, 1);
        OH_AudioStreamBuilder_SetSampleFormat(b, SAMPLE_S16LE);
        OH_AudioStreamBuilder_SetEncodingType(b, ENCODING_RAW);
        let mut s = null_mut();
        let made = set(b) == AUDIO_OK
            && if kind == STREAM_RENDERER {
                OH_AudioStreamBuilder_GenerateRenderer(b, &mut s) == AUDIO_OK
            } else {
                OH_AudioStreamBuilder_GenerateCapturer(b, &mut s) == AUDIO_OK
            };
        OH_AudioStreamBuilder_Destroy(b);
        if made && !s.is_null() {
            Some(StreamPtr(s as usize))
        } else {
            None
        }
    }
}

/// What is queued for the speaker, and the stream playing it.
struct Speaker {
    stream: Option<StreamPtr>,
    rate: u32,
    queued: VecDeque<u8>,
}

static SPEAKER: Mutex<Speaker> = Mutex::new(Speaker {
    stream: None,
    rate: 0,
    queued: VecDeque::new(),
});
/// Told whenever the queue runs dry or is dropped.
static HEARD: Condvar = Condvar::new();

extern "C" fn on_write(_s: *mut Stream, _u: *mut c_void, buffer: *mut c_void, length: i32) -> i32 {
    let out = unsafe { std::slice::from_raw_parts_mut(buffer as *mut u8, length.max(0) as usize) };
    let mut speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
    let n = out.len().min(speaker.queued.len());
    for (o, b) in out.iter_mut().zip(speaker.queued.drain(..n)) {
        *o = b;
    }
    out[n..].fill(0);
    if speaker.queued.is_empty() {
        HEARD.notify_all();
    }
    0
}
extern "C" fn on_write_error(_s: *mut Stream, _u: *mut c_void, _e: i32) -> i32 {
    // a stream that failed plays nothing more: what waits on it goes on
    let mut speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
    speaker.queued.clear();
    HEARD.notify_all();
    0
}

/// Stop and let go of a renderer. Never with the speaker's lock held: the system may be in `on_write`, waiting
/// for it.
fn release_renderer(stream: Option<StreamPtr>) {
    if let Some(s) = stream {
        unsafe {
            OH_AudioRenderer_Stop(s.0 as *mut Stream);
            OH_AudioRenderer_Release(s.0 as *mut Stream);
        }
    }
}

/// Bytes of a `Vec<u8>` as UniFFI writes it in a buffer: its length (i32, big-endian), then the bytes.
fn bytes_of(buf: RustBuffer) -> Vec<u8> {
    let v = buf.destroy_into_vec();
    if v.len() < 4 {
        Vec::new()
    } else {
        v[4..].to_vec()
    }
}
fn buffer_of(bytes: &[u8]) -> RustBuffer {
    let mut v = Vec::with_capacity(bytes.len() + 4);
    v.extend_from_slice(&(bytes.len() as i32).to_be_bytes());
    v.extend_from_slice(bytes);
    RustBuffer::from_vec(v)
}

pub(crate) extern "C" fn desk_host_play(
    _h: u64,
    rate: u32,
    pcm: RustBuffer,
    last: i8,
    out: *mut RustBuffer,
    _status: *mut RustCallStatus,
) {
    let why = play_ohos(rate, pcm, last);
    unsafe { *out = <Option<String> as uniffi::Lower<airband_radio::UniFfiTag>>::lower(why) };
}

fn play_ohos(rate: u32, pcm: RustBuffer, last: i8) -> Option<String> {
    let pcm = bytes_of(pcm);
    let mut speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
    if speaker.stream.is_none() || speaker.rate != rate {
        let old = speaker.stream.take();
        drop(speaker);
        release_renderer(old);
        speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
        let callbacks = RendererCallbacks {
            on_write_data: on_write,
            on_stream_event: on_event,
            on_interrupt_event: on_interrupt,
            on_error: on_write_error,
        };
        speaker.stream = unsafe {
            stream(STREAM_RENDERER, rate, |b| {
                OH_AudioStreamBuilder_SetRendererInfo(b, USAGE_VOICE_ASSISTANT);
                OH_AudioStreamBuilder_SetRendererCallback(b, callbacks, null_mut())
            })
        };
        speaker.rate = rate;
        if let Some(s) = speaker.stream {
            unsafe { OH_AudioRenderer_Start(s.0 as *mut Stream) };
        } else {
            log("the speaker could not be opened");
        }
    }
    if speaker.stream.is_none() {
        return Some("The speaker could not be opened.".into());
    }
    speaker.queued.extend(pcm);
    if last == 0 {
        return None;
    }
    // the last of it: wait until everything queued has been handed to the system, then for it to be heard
    while !speaker.queued.is_empty() {
        let (s, _) = HEARD
            .wait_timeout(speaker, Duration::from_millis(500))
            .unwrap_or_else(|e| e.into_inner());
        speaker = s;
        if speaker.stream.is_none() {
            return None;
        }
    }
    drop(speaker);
    std::thread::sleep(Duration::from_millis(250));
    let mut speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
    if speaker.queued.is_empty() {
        let old = speaker.stream.take();
        drop(speaker);
        release_renderer(old);
    }
    None
}

/// He stopped the reading, or put the phone away: what is queued is dropped.
pub(crate) fn stop_playing() {
    let mut speaker = SPEAKER.lock().unwrap_or_else(|e| e.into_inner());
    speaker.queued.clear();
    let old = speaker.stream.take();
    HEARD.notify_all();
    drop(speaker);
    release_renderer(old);
}

/// The microphone: the stream, and what it has heard that the core has not read yet.
struct Mic {
    stream: Option<StreamPtr>,
    heard: VecDeque<u8>,
}

static MIC: Mutex<Mic> = Mutex::new(Mic {
    stream: None,
    heard: VecDeque::new(),
});
static SOUND: Condvar = Condvar::new();

extern "C" fn on_read(_s: *mut Stream, _u: *mut c_void, buffer: *mut c_void, length: i32) -> i32 {
    let data = unsafe { std::slice::from_raw_parts(buffer as *const u8, length.max(0) as usize) };
    let mut mic = MIC.lock().unwrap_or_else(|e| e.into_inner());
    if mic.stream.is_some() {
        mic.heard.extend(data);
        SOUND.notify_all();
    }
    0
}
extern "C" fn on_read_error(_s: *mut Stream, _u: *mut c_void, _e: i32) -> i32 {
    log("the microphone failed");
    0
}

static MIC_START_FAILURE: Mutex<&str> = Mutex::new("");

pub(crate) fn mic_start_failure() -> &'static str {
    *MIC_START_FAILURE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) extern "C" fn desk_host_record_start(
    _h: u64,
    rate: u32,
    out: *mut i8,
    _status: *mut RustCallStatus,
) {
    let old = MIC.lock().unwrap_or_else(|e| e.into_inner()).stream.take();
    release_capturer(old);
    let callbacks = CapturerCallbacks {
        on_read_data: on_read,
        on_stream_event: on_event,
        on_interrupt_event: on_interrupt,
        on_error: on_read_error,
    };
    let made = unsafe {
        stream(STREAM_CAPTURER, rate, |b| {
            OH_AudioStreamBuilder_SetCapturerInfo(b, SOURCE_VOICE_RECOGNITION);
            OH_AudioStreamBuilder_SetCapturerCallback(b, callbacks, null_mut())
        })
    };
    let allocated = made.is_some();
    let started = match made {
        Some(s) => {
            {
                let mut mic = MIC.lock().unwrap_or_else(|e| e.into_inner());
                mic.stream = Some(s);
                mic.heard.clear();
            }
            if unsafe { OH_AudioCapturer_Start(s.0 as *mut Stream) } == AUDIO_OK {
                true
            } else {
                let s = MIC.lock().unwrap_or_else(|e| e.into_inner()).stream.take();
                release_capturer(s);
                false
            }
        }
        None => false,
    };
    *MIC_START_FAILURE.lock().unwrap_or_else(|e| e.into_inner()) = if started { "" } else if allocated { "Starting microphone capture" } else { "Opening microphone stream" };
    if !started {
        log(mic_start_failure());
    }
    unsafe { *out = started as i8 };
}

pub(crate) extern "C" fn desk_host_record_read(
    _h: u64,
    out: *mut RustBuffer,
    _status: *mut RustCallStatus,
) {
    let mut mic = MIC.lock().unwrap_or_else(|e| e.into_inner());
    while mic.heard.is_empty() && mic.stream.is_some() {
        let (m, _) = SOUND
            .wait_timeout(mic, Duration::from_millis(500))
            .unwrap_or_else(|e| e.into_inner());
        mic = m;
    }
    let bytes: Vec<u8> = mic.heard.drain(..).collect();
    unsafe { *out = buffer_of(&bytes) };
}

/// Stop and let go of a capturer, never with the microphone's lock held (the system may be in `on_read`). What
/// waits in `record_read` is told, and finds the microphone shut.
fn release_capturer(stream: Option<StreamPtr>) {
    SOUND.notify_all();
    if let Some(s) = stream {
        unsafe {
            OH_AudioCapturer_Stop(s.0 as *mut Stream);
            OH_AudioCapturer_Release(s.0 as *mut Stream);
        }
    }
}

pub(crate) extern "C" fn desk_host_record_stop(
    _h: u64,
    _out: *mut c_void,
    _status: *mut RustCallStatus,
) {
    stop_recording();
}

/// The microphone stops: what waits in `record_read` finds it shut, and what he said ends there. Called when the
/// core says a tap closed it (`MicTap::Closed`) or he cancelled, as the iPhone closes its own microphone.
pub(crate) fn stop_recording() {
    let old = MIC.lock().unwrap_or_else(|e| e.into_inner()).stream.take();
    release_capturer(old);
}
