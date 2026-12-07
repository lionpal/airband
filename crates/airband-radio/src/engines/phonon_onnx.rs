//! `phonon-onnx`: the phone's listening model, Fermion's Phonon 2.5 English, run where Core ML is not (Windows,
//! Linux), compiled in with the `phonon-onnx` feature. Its numbers are the very file the phone's Core ML model was
//! made from (`model.fermion`); its encoder is a graph for ONNX Runtime (`encoder.onnx`, made by
//! `tools/phonon-onnx/build_encoder.py`), with the encoder's large layers added from that file as it loads; the
//! front end before it and the decoder after it are here.
//!
//! It is given a whole recording and gives back the words, as the phone's engine does: the core shows his words
//! while he talks by reading the recording so far again (`ears.rs`), as for any model.
use super::{ByHost, Engine, Loaded, Trouble};
use crate::models::Model;
use ort::session::Session;
use std::path::Path;

mod fermion;
mod mel;
mod onnx;
mod tdt;

pub(super) struct PhononOnnx;

/// The model's files, as its row lists them.
const NUMBERS: &str = "model.fermion";
const GRAPH: &str = "encoder.onnx";
const PIECES: &str = "vocab.txt";

/// The longest recording read in one pass: the encoder looks at every step from every other, so its work and
/// its memory grow with the square of the length. A longer one is read in parts cut where he paused, as the
/// phone's engine reads one longer than its 35 s.
const ONE_PASS: usize = 35 * 16_000;
/// Where a longer recording is cut: the quietest moment in the last ten seconds before 30.
const PART: usize = 30 * 16_000;
const PART_SEARCH: usize = 10 * 16_000;

impl Engine for PhononOnnx {
    fn load(&self, folder: &Path, _: &Model) -> Result<Box<dyn Loaded>, Trouble> {
        Ok(Box::new(Phonon::load(folder, On::BEST)?))
    }
}

impl Phonon {
    fn load(folder: &Path, on: On) -> Result<Phonon, Trouble> {
        let read = |name: &str| airband_io::files::read_bytes(&folder.join(name)).map_err(|e| Trouble::engine(format!("{name}: {e}")))?.ok_or_else(|| Trouble::engine(format!("{name} is not there")));
        let numbers = read(NUMBERS)?;
        let records = fermion::records(&numbers).map_err(|why| Trouble::engine(format!("{NUMBERS}: {why}")))?;
        let pieces: Vec<String> = String::from_utf8(read(PIECES)?).map_err(|e| Trouble::engine(format!("{PIECES}: {e}")))?.lines().map(str::to_string).collect();
        let decoder = tdt::Decoder::from(&records, pieces).map_err(|why| Trouble::engine(format!("{NUMBERS}: {why}")))?;
        // the encoder's large layers, made from the numbers file: each as two planes of -1, 0 and 1
        let mut planes = Vec::new();
        for (name, r) in records.iter().filter(|(_, r)| r.kind == "five_value") {
            let (packed, scales) = r.planes().map_err(|why| Trouble::engine(format!("{NUMBERS}: {name}: {why}")))?;
            let (n, k) = (2 * r.shape[0], r.shape[1]);
            planes.push(onnx::Initializer { name: format!("{name}.planes"), dims: vec![n, k / fermion::BLOCK, fermion::BLOCK / 4], element: onnx::UINT8, raw: packed });
            planes.push(onnx::Initializer { name: format!("{name}.scales"), dims: vec![scales.len()], element: onnx::FLOAT, raw: scales.iter().flat_map(|s| s.to_le_bytes()).collect() });
        }
        drop(records);
        drop(numbers);
        let model = onnx::with_initializers(&read(GRAPH)?, &planes).map_err(|why| Trouble::engine(format!("{GRAPH}: {why}")))?;
        drop(planes);
        let encoder = encoder(&model, on)?;
        Ok(Phonon { encoder, decoder, mel: mel::Mel::new() })
    }
}

/// What the encoder is run on: the CPU, or the device's GPU through ONNX Runtime's WebGPU (Vulkan underneath on
/// Android), which has a kernel of its own for the 2-bit layers. Android's Neural Networks API is no use here: it
/// takes no graph whose length is not fixed, nor these layers, and was left with 4 of the graph's 1929 nodes.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(not(test), allow(dead_code, reason = "which is made depends on the build"))]
enum On {
    Cpu,
    Gpu,
}

impl On {
    #[cfg(feature = "phonon-onnx-webgpu")]
    const BEST: On = On::Gpu;
    #[cfg(not(feature = "phonon-onnx-webgpu"))]
    const BEST: On = On::Cpu;
}

/// The encoder's session, on `on` if it can be, else on the CPU: a device whose GPU will not take the graph, or
/// fails on it, reads as one without a GPU at all.
fn encoder(model: &[u8], on: On) -> Result<Session, Trouble> {
    let cpu = || Session::builder(environment()?).and_then(|b| b.with_intra_threads(threads())?.commit_from_memory(model)).map_err(Trouble::engine);
    if on == On::Cpu {
        return cpu();
    }
    match on_gpu(model) {
        Ok(s) => Ok(s),
        Err(why) => {
            crate::log::line(format_args!("the listening model is on the CPU: the GPU did not take it ({why})"));
            cpu()
        }
    }
}

/// The encoder's session on the GPU, tried once on a second of quiet before it is trusted: a driver that fails,
/// fails here and not on his words.
#[cfg(feature = "phonon-onnx-webgpu")]
fn on_gpu(model: &[u8]) -> Result<Session, String> {
    let gpu = ort::ep::WebGPU::default().build().error_on_failure();
    let mut session = Session::builder(environment().map_err(|t| format!("{t:?}"))?)
        .and_then(|b| b.with_intra_threads(threads())?.with_execution_providers([gpu])?.commit_from_memory(model))
        .map_err(|e| e.to_string())?;
    let quiet = ort::value::Tensor::from_array(([1usize, 100, mel::BANDS], vec![0f32; 100 * mel::BANDS])).map_err(|e| e.to_string())?;
    session.run(ort::inputs!["features" => quiet]).map_err(|e| e.to_string())?;
    Ok(session)
}

#[cfg(not(feature = "phonon-onnx-webgpu"))]
fn on_gpu(_: &[u8]) -> Result<Session, String> {
    Err("this build does not have it".into())
}

/// ONNX Runtime's environment, made once for the app: telemetry off, as nothing about what he says leaves the
/// computer.
fn environment() -> Result<&'static ort::environment::Environment, Trouble> {
    static ENV: std::sync::OnceLock<Result<ort::environment::Environment, String>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("airband").with_telemetry(false).with_logger(std::sync::Arc::new(said)).build().map_err(|e| e.to_string())).as_ref().map_err(Trouble::engine)
}

/// What ONNX Runtime says, to the core's log when it is a warning or a fault (why the GPU did not take the graph,
/// or part of it): the rest is noise. A test with PHONON_ONNX_LOG set keeps all of it.
fn said(level: ort::logging::LogLevel, _: &str, _: &str, _: &str, message: &str) {
    if level >= ort::logging::LogLevel::Warning || (cfg!(test) && std::env::var_os("PHONON_ONNX_LOG").is_some()) {
        crate::log::line(format_args!("onnx runtime: {message}"));
    }
}

/// How many threads a reading uses: one a core (half the threads the system counts, each core running two), the
/// most that makes it quicker, leaving the window and the sound their share of the computer.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get() / 2).max(1)
}

struct Phonon {
    encoder: Session,
    decoder: tdt::Decoder,
    mel: mel::Mel,
}

impl Phonon {
    /// The words in one part of a recording.
    fn words(&mut self, sound: &[f32]) -> Result<String, Trouble> {
        let bands = self.mel.bands(sound);
        if bands.is_empty() {
            return Ok(String::new());
        }
        let frames = bands.len() / mel::BANDS;
        let input = ort::value::Tensor::from_array(([1usize, frames, mel::BANDS], bands)).map_err(Trouble::engine)?;
        let out = self.encoder.run(ort::inputs!["features" => input]).map_err(Trouble::engine)?;
        let (_, encoded) = out["projected"].try_extract_tensor::<f32>().map_err(Trouble::engine)?;
        let pieces = self.decoder.read(encoded);
        Ok(self.decoder.text(&pieces))
    }
}

impl Loaded for Phonon {
    fn speak(&mut self, _: ByHost, _: &str, _: &str, _: &mut dyn FnMut(&[u8]), _: &dyn Fn() -> bool) -> Result<(), Trouble> {
        Err(Trouble::said("this model listens and does not speak"))
    }

    fn hear(&mut self, _: ByHost, pcm: Vec<u8>) -> Result<String, Trouble> {
        let sound: Vec<f32> = pcm.as_chunks::<2>().0.iter().map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0).collect();
        let mut said = Vec::new();
        for part in parts(&sound) {
            let words = self.words(part)?;
            if !words.is_empty() {
                said.push(words);
            }
        }
        Ok(said.join(" "))
    }
}

/// A recording cut into parts the encoder reads in one pass each: whole when it is short enough, else each part
/// up to [`PART`] long and ended at the quietest tenth of a second near its end, so that no word is cut.
fn parts(sound: &[f32]) -> Vec<&[f32]> {
    let mut out = Vec::new();
    let mut rest = sound;
    while rest.len() > ONE_PASS {
        let tenth = 1600;
        let quiet = |at: usize| rest[at..at + tenth].iter().map(|s| s * s).sum::<f32>();
        let cut = (PART - PART_SEARCH..PART).step_by(tenth / 2).min_by(|a, b| quiet(*a).total_cmp(&quiet(*b))).map_or(PART, |at| at + tenth / 2);
        let (part, after) = rest.split_at(cut);
        out.push(part);
        rest = after;
    }
    out.push(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_recording_is_cut_where_he_paused() {
        // 50 s of sound with a pause at 24 s
        let mut sound = vec![0.5f32; 50 * 16_000];
        sound[24 * 16_000..24 * 16_000 + 3200].fill(0.0);
        let p = parts(&sound);
        assert_eq!(p.len(), 2);
        assert!((24 * 16_000..24 * 16_000 + 3200).contains(&p[0].len()), "cut at {}", p[0].len());
        assert_eq!(p[0].len() + p[1].len(), sound.len());
        // one short enough is read whole
        assert_eq!(parts(&sound[..ONE_PASS]).len(), 1);
    }

    /// The sound of a WAV file: its `data` chunk (taken to be 16 kHz 16-bit mono).
    fn data(wav: &[u8]) -> Vec<u8> {
        let mut at = 12;
        while at + 8 <= wav.len() {
            let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
            if &wav[at..at + 4] == b"data" {
                return wav[at + 8..(at + 8 + size).min(wav.len())].to_vec();
            }
            at += 8 + size + (size & 1);
        }
        panic!("no sound in it")
    }

    /// The model itself on recordings of known words. Run by hand, with the model's files in a folder:
    ///   PHONON_ONNX_DIR=<folder> PHONON_ONNX_WAV=<16 kHz 16-bit mono .wav>=<what is said>[;…] \
    ///   cargo test --release -p airband-radio --features phonon-onnx phonon_onnx_hears -- --ignored --nocapture
    #[test]
    #[ignore]
    fn phonon_onnx_hears() {
        let dir = std::env::var("PHONON_ONNX_DIR").expect("PHONON_ONNX_DIR");
        let began = std::time::Instant::now();
        // PHONON_ONNX_ON says what to run it on: cpu or gpu (the build's own choice when unset)
        let on = match std::env::var("PHONON_ONNX_ON").as_deref() {
            Ok("cpu") => On::Cpu,
            Ok("gpu") => On::Gpu,
            _ => On::BEST,
        };
        let mut loaded = Phonon::load(Path::new(&dir), on).unwrap_or_else(|e| panic!("{e:?}"));
        println!("loaded on {on:?} in {:.1} s", began.elapsed().as_secs_f32());
        for case in std::env::var("PHONON_ONNX_WAV").expect("PHONON_ONNX_WAV").split(';') {
            let (wav, want) = case.split_once('=').expect("<wav>=<words>");
            let pcm = data(&airband_io::files::read_bytes(Path::new(wav)).unwrap().expect("the recording is there"));
            let seconds = pcm.len() as f32 / 32_000.0;
            let at = std::time::Instant::now();
            let heard = loaded.hear(&|_, _, _, _| None, pcm.clone()).unwrap();
            let first = at.elapsed().as_secs_f32();
            // again, as the core reads a recording again and again while he talks
            let at = std::time::Instant::now();
            loaded.hear(&|_, _, _, _| None, pcm).unwrap();
            println!("{wav}: {seconds:.1} s of sound in {first:.2} s, then {:.2} s: {heard}", at.elapsed().as_secs_f32());
            assert_eq!(heard, want);
        }
    }
}
