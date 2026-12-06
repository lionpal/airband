//! The decoder and its greedy reading (TDT: token and duration), run here: a two-layer LSTM over the words so far
//! and a joint that, for one step of the encoder and the words so far, gives the next piece of a word (or none)
//! and how many steps to move on. Small beside the encoder, and run one step at a time, so plain loops do.
use super::fermion::Record;
use std::collections::BTreeMap;

/// The joint's choices after the vocabulary: how many encoder steps to move on.
const DURATIONS: [usize; 5] = [0, 1, 2, 3, 4];
/// The most pieces read at one step before it is moved on from, as NeMo's greedy reading allows.
const MOST_AT_ONE_STEP: usize = 10;

/// The decoder's numbers, as 32-bit floats.
pub(super) struct Decoder {
    /// The pieces of words, by number; the one after the last is "nothing here" (blank).
    pub(super) pieces: Vec<String>,
    width: usize,
    embedding: Vec<f32>,
    /// Each layer's input and hidden weights, and its two biases added together.
    layers: Vec<(Vec<f32>, Vec<f32>, Vec<f32>)>,
    projector: (Vec<f32>, Vec<f32>),
    head: (Vec<f32>, Vec<f32>),
}

/// What the decoder holds between pieces: each layer's hidden and cell state, and its output projected.
#[derive(Clone)]
struct State {
    h: Vec<Vec<f32>>,
    c: Vec<Vec<f32>>,
    out: Vec<f32>,
}

impl Decoder {
    pub(super) fn from(records: &BTreeMap<String, Record>, pieces: Vec<String>) -> Result<Decoder, String> {
        let floats = |name: &str| records.get(name).ok_or_else(|| format!("it has no {name}"))?.floats();
        let width = records.get("decoder.decoder_projector.bias").map_or(0, |r| r.shape[0]);
        let mut layers = Vec::new();
        for l in 0.. {
            let Some(_) = records.get(&format!("decoder.lstm.weight_ih_l{l}")) else { break };
            let (bi, bh) = (floats(&format!("decoder.lstm.bias_ih_l{l}"))?, floats(&format!("decoder.lstm.bias_hh_l{l}"))?);
            layers.push((floats(&format!("decoder.lstm.weight_ih_l{l}"))?, floats(&format!("decoder.lstm.weight_hh_l{l}"))?, bi.iter().zip(&bh).map(|(a, b)| a + b).collect()));
        }
        let d = Decoder {
            width,
            embedding: floats("decoder.embedding.weight")?,
            layers,
            projector: (floats("decoder.decoder_projector.weight")?, floats("decoder.decoder_projector.bias")?),
            head: (floats("joint.head.weight")?, floats("joint.head.bias")?),
            pieces,
        };
        if width == 0 || d.layers.is_empty() || d.embedding.len() != (d.pieces.len() + 1) * width || d.head.1.len() != d.pieces.len() + 1 + DURATIONS.len() {
            return Err("its decoder is not the shape of its vocabulary".into());
        }
        Ok(d)
    }

    fn blank(&self) -> usize {
        self.pieces.len()
    }

    /// The decoder after `piece`, from `state` (or from the start).
    fn step(&self, piece: usize, state: Option<&State>) -> State {
        let w = self.width;
        let mut x = self.embedding[piece * w..(piece + 1) * w].to_vec();
        let mut next = State { h: Vec::new(), c: Vec::new(), out: Vec::new() };
        for (l, (wi, wh, b)) in self.layers.iter().enumerate() {
            let zero = vec![0.0; w];
            let (h, c) = state.map_or((&zero, &zero), |s| (&s.h[l], &s.c[l]));
            let mut gates = b.clone();
            matvec_add(wi, &x, &mut gates);
            matvec_add(wh, h, &mut gates);
            // PyTorch's order of the gates: input, forget, cell, output
            let (mut h2, mut c2) = (vec![0.0; w], vec![0.0; w]);
            for j in 0..w {
                let (i, f, g, o) = (sigmoid(gates[j]), sigmoid(gates[w + j]), gates[2 * w + j].tanh(), sigmoid(gates[3 * w + j]));
                c2[j] = f * c[j] + i * g;
                h2[j] = o * c2[j].tanh();
            }
            x = h2.clone();
            next.h.push(h2);
            next.c.push(c2);
        }
        let mut out = self.projector.1.clone();
        matvec_add(&self.projector.0, &x, &mut out);
        next.out = out;
        next
    }

    /// The pieces of words in `encoded` (the encoder's steps, each already projected to the joint's width).
    pub(super) fn read(&self, encoded: &[f32]) -> Vec<usize> {
        let w = self.width;
        let steps = encoded.len() / w;
        let blank = self.blank();
        let mut state = self.step(blank, None);
        let (mut t, mut at_this_step, mut pieces) = (0, 0, Vec::new());
        let mut joint = vec![0.0f32; w];
        let mut logits = vec![0.0f32; self.head.1.len()];
        while t < steps {
            for (j, v) in joint.iter_mut().enumerate() {
                *v = (encoded[t * w + j] + state.out[j]).max(0.0);
            }
            logits.copy_from_slice(&self.head.1);
            matvec_add(&self.head.0, &joint, &mut logits);
            let piece = argmax(&logits[..=blank]);
            let mut moved = DURATIONS[argmax(&logits[blank + 1..])];
            if piece == blank {
                // nothing here: always move on
                moved = moved.max(1);
            } else {
                pieces.push(piece);
                state = self.step(piece, Some(&state));
                at_this_step += 1;
                if moved == 0 && at_this_step >= MOST_AT_ONE_STEP {
                    moved = 1;
                }
            }
            if moved > 0 {
                at_this_step = 0;
            }
            t += moved;
        }
        pieces
    }

    /// The words the pieces spell: each piece's "▁" is a space before it; the model's own marks are left out.
    pub(super) fn text(&self, pieces: &[usize]) -> String {
        let mut out = String::new();
        for p in pieces {
            let piece = &self.pieces[*p];
            if piece.starts_with('<') && piece.ends_with('>') {
                continue;
            }
            out.push_str(&piece.replace('\u{2581}', " "));
        }
        out.trim().to_string()
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, v) in x.iter().enumerate() {
        if *v > x[best] {
            best = i;
        }
    }
    best
}

/// `out += m · x`, for `m` a row-major matrix of `out.len()` rows by `x.len()`. Eight sums a row at once, so the
/// compiler can keep them in one vector register.
fn matvec_add(m: &[f32], x: &[f32], out: &mut [f32]) {
    let k = x.len();
    for (row, o) in m.chunks_exact(k).zip(out.iter_mut()) {
        let mut acc = [0.0f32; 8];
        let rest = row.len() / 8 * 8;
        for (r, xs) in row.as_chunks::<8>().0.iter().zip(x.as_chunks::<8>().0) {
            for i in 0..8 {
                acc[i] += r[i] * xs[i];
            }
        }
        let tail: f32 = row[rest..].iter().zip(&x[rest..]).map(|(a, b)| a * b).sum();
        *o += acc.iter().sum::<f32>() + tail;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder whose state is always 0 and whose joint gives each of its outputs straight from one number of the
    /// encoder's step: a step can be written to pick any piece and any duration, so each rule can be seen.
    fn toy(pieces: &[&str]) -> Decoder {
        let rows = pieces.len() + 1 + DURATIONS.len();
        Decoder {
            pieces: pieces.iter().map(|p| p.to_string()).collect(),
            width: rows,
            embedding: vec![0.0; (pieces.len() + 1) * rows],
            layers: vec![(vec![0.0; 4 * rows * rows], vec![0.0; 4 * rows * rows], vec![0.0; 4 * rows])],
            projector: (vec![0.0; rows * rows], vec![0.0; rows]),
            head: ((0..rows * rows).map(|i| if i / rows == i % rows { 1.0 } else { 0.0 }).collect(), vec![0.0; rows]),
        }
    }

    /// An encoder step at which the joint picks `piece` (the blank is `pieces.len()`) and moves `by`.
    fn step(d: &Decoder, piece: usize, by: usize) -> Vec<f32> {
        let mut s = vec![0.0; d.width];
        s[piece] = 1.0;
        s[d.pieces.len() + 1 + by] = 1.0;
        s
    }

    #[test]
    fn pieces_are_read_with_their_durations_and_spelled_as_words() {
        let d = toy(&["\u{2581}demo", "\u{2581}site", "\u{2581}1", ".", "<|nospeech|>"]);
        let blank = d.blank();
        let encoded: Vec<f32> = [
            // "demo", and two steps on: step 1 is never read
            step(&d, 0, 2),
            step(&d, 3, 1),
            // nothing here, though it says to stay: one step on all the same
            step(&d, blank, 0),
            // "site", staying: read again and again until ten have been read here, then one on
            step(&d, 1, 0),
            // "1" and "." a step each
            step(&d, 2, 1),
            step(&d, 3, 1),
        ]
        .concat();
        let pieces = d.read(&encoded);
        assert_eq!(pieces, [vec![0], vec![1; MOST_AT_ONE_STEP], vec![2, 3]].concat());
        // the model's own marks are not words
        assert_eq!(d.text(&[0, 1, 2, 3, 4]), "demo site 1.");
    }

    #[test]
    fn a_matrix_times_a_vector_is_the_plain_sum() {
        let (rows, k) = (3, 19);
        let m: Vec<f32> = (0..rows * k).map(|i| (i % 7) as f32 - 3.0).collect();
        let x: Vec<f32> = (0..k).map(|i| i as f32 * 0.5).collect();
        let mut out = vec![1.0; rows];
        matvec_add(&m, &x, &mut out);
        for r in 0..rows {
            let want = 1.0 + (0..k).map(|i| m[r * k + i] * x[i]).sum::<f32>();
            assert!((out[r] - want).abs() < 1e-3);
        }
    }
}
