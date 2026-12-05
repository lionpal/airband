//! What the encoder hears: a recording turned into 128 log-mel bands every 10 ms, each band normalised over the
//! recording, as NeMo's preprocessor and `transformers`' `ParakeetFeatureExtractor` make them for Parakeet TDT
//! (and so for Phonon, which keeps its front end): a pre-emphasis of 0.97, a 400-sample Hann window in a 512-point
//! transform centred on each frame, Slaney's mel scale and area normalisation, log of the power plus 2^-24.

/// Bands each frame.
pub(super) const BANDS: usize = 128;
const FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const RATE: f64 = 16_000.0;
const PREEMPHASIS: f32 = 0.97;
const LOG_GUARD: f32 = 1.0 / 16_777_216.0;
const EPSILON: f32 = 1e-5;

/// The front end, with what it works out once.
pub(super) struct Mel {
    /// The window, placed in the middle of the transform's 512 samples.
    window: Vec<f32>,
    /// Each band's weight on each of the transform's 257 bins: only the bins it covers, from `first`.
    filters: Vec<(usize, Vec<f32>)>,
    fft: Fft,
}

impl Mel {
    pub(super) fn new() -> Mel {
        // symmetric Hann ("periodic=False"), as torch.hann_window makes it for the reference
        let pad = (FFT - WINDOW) / 2;
        let mut window = vec![0.0f32; FFT];
        for (i, w) in window[pad..pad + WINDOW].iter_mut().enumerate() {
            *w = (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (WINDOW - 1) as f64).cos()) as f32;
        }
        Mel { window, filters: filters(), fft: Fft::new(FFT) }
    }

    /// The bands of a recording (16 kHz samples between -1 and 1): frame after frame of [`BANDS`] numbers, one
    /// frame for each whole 10 ms. Nothing for less than two frames, which cannot be normalised.
    pub(super) fn bands(&self, sound: &[f32]) -> Vec<f32> {
        let frames = sound.len() / HOP;
        if frames < 2 {
            return Vec::new();
        }
        // pre-emphasis, then half a transform of silence each side so that each frame is centred on its 10 ms
        let half = FFT / 2;
        let mut padded = vec![0.0f32; sound.len() + FFT];
        padded[half] = sound[0];
        for i in 1..sound.len() {
            padded[half + i] = sound[i] - PREEMPHASIS * sound[i - 1];
        }
        let mut out = vec![0.0f32; frames * BANDS];
        let (mut re, mut im) = (vec![0.0f32; FFT], vec![0.0f32; FFT]);
        let mut power = vec![0.0f32; FFT / 2 + 1];
        for f in 0..frames {
            let at = f * HOP;
            for i in 0..FFT {
                re[i] = padded[at + i] * self.window[i];
                im[i] = 0.0;
            }
            self.fft.run(&mut re, &mut im);
            for (k, p) in power.iter_mut().enumerate() {
                *p = re[k] * re[k] + im[k] * im[k];
            }
            for (b, (first, weights)) in self.filters.iter().enumerate() {
                let e: f32 = weights.iter().zip(&power[*first..]).map(|(w, p)| w * p).sum();
                out[f * BANDS + b] = (e + LOG_GUARD).ln();
            }
        }
        // each band to a mean of 0 and a deviation of 1 over the recording (the deviation of a sample, n - 1)
        for b in 0..BANDS {
            let band = || (0..frames).map(|f| out[f * BANDS + b]);
            let mean = band().map(f64::from).sum::<f64>() / frames as f64;
            let var = band().map(|x| (f64::from(x) - mean).powi(2)).sum::<f64>() / (frames - 1) as f64;
            let (mean, std) = (mean as f32, var.sqrt() as f32);
            for f in 0..frames {
                out[f * BANDS + b] = (out[f * BANDS + b] - mean) / (std + EPSILON);
            }
        }
        out
    }
}

/// Slaney's mel scale: linear to 1 kHz, logarithmic above.
fn mel(hz: f64) -> f64 {
    let (sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let min_log_mel = min_log_hz / sp;
    if hz < min_log_hz { hz / sp } else { min_log_mel + (hz / min_log_hz).ln() / (6.4f64.ln() / 27.0) }
}
fn hz(mel: f64) -> f64 {
    let (sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let min_log_mel = min_log_hz / sp;
    if mel < min_log_mel { mel * sp } else { min_log_hz * ((6.4f64.ln() / 27.0) * (mel - min_log_mel)).exp() }
}

/// The 128 triangular bands from 0 to 8 kHz over the 257 bins, each scaled by 2 over its width (Slaney's area
/// normalisation), as `transformers`' `mel_filter_bank` makes them.
fn filters() -> Vec<(usize, Vec<f32>)> {
    let bins = FFT / 2 + 1;
    let (lo, hi) = (mel(0.0), mel(RATE / 2.0));
    let edges: Vec<f64> = (0..BANDS + 2).map(|i| hz(lo + (hi - lo) * i as f64 / (BANDS + 1) as f64)).collect();
    let bin_hz: Vec<f64> = (0..bins).map(|k| (RATE / 2.0) * k as f64 / (bins - 1) as f64).collect();
    (0..BANDS)
        .map(|b| {
            let (left, centre, right) = (edges[b], edges[b + 1], edges[b + 2]);
            let norm = 2.0 / (right - left);
            let weights: Vec<f32> = bin_hz.iter().map(|&f| ((f - left) / (centre - left)).min((right - f) / (right - centre)).max(0.0) * norm).map(|w| w as f32).collect();
            let first = weights.iter().position(|&w| w > 0.0).unwrap_or(0);
            let last = weights.iter().rposition(|&w| w > 0.0).unwrap_or(0);
            (first, weights[first..=last.max(first)].to_vec())
        })
        .collect()
}

/// A complex radix-2 transform of one size.
struct Fft {
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let angle = |k: usize| -2.0 * std::f64::consts::PI * k as f64 / n as f64;
        Fft { cos: (0..n / 2).map(|k| angle(k).cos() as f32).collect(), sin: (0..n / 2).map(|k| angle(k).sin() as f32).collect(), rev }
    }

    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = re.len();
        for (i, &j) in self.rev.iter().enumerate() {
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, s) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + len / 2);
                    let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn the_transform_is_the_plain_sum_it_stands_for() {
        let n = 16;
        let x: Vec<f32> = (0..n).map(|i| ((i * 7 % 5) as f32) - 1.5).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        Fft::new(n).run(&mut re, &mut im);
        for k in 0..n {
            let a = |i: usize| -2.0 * std::f64::consts::PI * (k * i) as f64 / n as f64;
            let (r, m): (f64, f64) = (0..n).map(|i| (f64::from(x[i]) * a(i).cos(), f64::from(x[i]) * a(i).sin())).fold((0.0, 0.0), |(r, m), (a, b)| (r + a, m + b));
            assert!((f64::from(re[k]) - r).abs() < 1e-4 && (f64::from(im[k]) - m).abs() < 1e-4, "bin {k}");
        }
    }

    #[test]
    fn the_bands_are_the_references_own() {
        // transformers' mel_filter_bank(257, 128, 0, 8000, 16000, norm="slaney", mel_scale="slaney"): band 0 is bin
        // 1 alone, band 64 bins 54 to 56, band 127 bins 244 to 255
        let f = filters();
        assert_eq!((f[0].0, f[0].1.len()), (1, 1));
        assert!((f[0].1[0] - 0.028_377_542).abs() < 1e-7, "{}", f[0].1[0]);
        assert_eq!((f[64].0, f[64].1.len()), (54, 3));
        assert_eq!((f[127].0, f[127].1.len()), (244, 12));
        let window = Mel::new().window;
        assert!(window[56] == 0.0 && window[455] == 0.0 && (window[56 + 200] - 0.999_984_5).abs() < 1e-6);
        // half a second of two tones and a sweep, as 16-bit samples: what ParakeetFeatureExtractor made of it
        let sound: Vec<f32> = (0..8000)
            .map(|i| {
                let t = f64::from(i) / 16_000.0;
                let x = 0.3 * (2.0 * PI * 440.0 * t).sin() + 0.1 * (2.0 * PI * 3000.0 * t).sin() + 0.05 * (2.0 * PI * (200.0 + 4000.0 * t) * t).sin();
                ((x as f32 * 32767.0).round()) / 32768.0
            })
            .collect();
        let bands = Mel::new().bands(&sound);
        assert_eq!(bands.len(), 50 * BANDS);
        for (frame, band, want) in [(0, 0, 5.228_995), (10, 5, -0.314_674_3), (25, 40, -0.451_611_76), (49, 127, 1.569_784_8), (30, 100, -0.397_047_7)] {
            let got = bands[frame * BANDS + band];
            assert!((got - want).abs() < 1e-3, "frame {frame} band {band}: {got}, not {want}");
        }
    }

    #[test]
    fn each_band_is_normalised_and_too_little_is_nothing() {
        let front = Mel::new();
        // a second of 1 kHz and then quiet: 100 frames, each band to a mean of 0 over them
        let tone: Vec<f32> = (0..16_000).map(|i| if i < 8000 { (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 16_000.0).sin() * 0.3 } else { 0.0 }).collect();
        let bands = front.bands(&tone);
        assert_eq!(bands.len(), 100 * BANDS);
        for b in [0, 40, 127] {
            assert!((0..100).map(|f| bands[f * BANDS + b]).sum::<f32>().abs() < 1e-3);
        }
        // silence is no band above another, and not a number divided by nothing
        assert!(front.bands(&[0.0; 16_000]).iter().all(|x| *x == 0.0));
        assert!(front.bands(&tone[..300]).is_empty());
    }
}
