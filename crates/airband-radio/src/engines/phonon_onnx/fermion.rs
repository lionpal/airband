//! The model's numbers as Fermion Research publishes them (`model.fermion`, the same file the phone's Core ML
//! model was made from): a JSON index, then each tensor in turn. The encoder's large layers are kept in five
//! values a row (`0`, `±lo`, `±hi`); the decoder's tables in 6-bit integers with a scale a row; the rest in
//! 16-bit floats. Read as `fermion_container.py` beside the model reads it.
use std::collections::BTreeMap;

/// One tensor of the file, as it is kept there.
pub(super) struct Record<'a> {
    pub(super) kind: String,
    pub(super) shape: Vec<usize>,
    pub(super) body: &'a [u8],
}

/// Every tensor in the file, by its name.
pub(super) fn records(file: &[u8]) -> Result<BTreeMap<String, Record<'_>>, String> {
    #[derive(serde::Deserialize)]
    struct Header {
        format: String,
        index: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        n: String,
        k: String,
        shape: Vec<usize>,
        b: usize,
    }
    let n = file.get(..8).map(|b| u64::from_le_bytes(b.try_into().expect("eight bytes")) as usize).ok_or("it is empty")?;
    let header: Header = file.get(8..8 + n).and_then(|h| serde_json::from_slice(h).ok()).ok_or("its index cannot be read")?;
    if header.format != FORMAT {
        return Err(format!("it is in the form \"{}\", not \"{FORMAT}\"", header.format));
    }
    let mut at = 8 + n;
    let mut all = BTreeMap::new();
    for e in header.index {
        let body = file.get(at..at + e.b).ok_or("it ends early")?;
        at += e.b;
        all.insert(e.n, Record { kind: e.k, shape: e.shape, body });
    }
    if at != file.len() {
        return Err("it runs on past its index".into());
    }
    Ok(all)
}

const FORMAT: &str = "fermion-five-value-parakeet-v1";

/// A 16-bit float as a 32-bit one.
pub(super) fn f16(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1f);
    let frac = u32::from(bits & 0x3ff);
    let out = match (exp, frac) {
        (0, 0) => sign,
        // below the smallest normal: an exact multiple of 2^-24
        (0, f) => {
            let v = f as f32 / 16_777_216.0;
            return if sign == 0 { v } else { -v };
        }
        (31, 0) => sign | 0x7f80_0000,
        (31, f) => sign | 0x7f80_0000 | (f << 13),
        (e, f) => sign | ((e + 112) << 23) | (f << 13),
    };
    f32::from_bits(out)
}

fn f16s(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes.as_chunks::<2>().0.iter().map(|b| f16(u16::from_le_bytes(*b)))
}

impl Record<'_> {
    fn count(&self) -> usize {
        self.shape.iter().product()
    }

    /// Its numbers, as 32-bit floats in its own shape: a 16-bit float tensor, or a table of 6-bit integers with a
    /// scale a row. A five-value layer is not wanted whole like this (see [`Record::planes`]).
    pub(super) fn floats(&self) -> Result<Vec<f32>, String> {
        match self.kind.as_str() {
            "fp16" if self.body.len() == 2 * self.count() => Ok(f16s(self.body).collect()),
            "int6" => {
                let rows = *self.shape.first().ok_or("a table with no rows")?;
                let total = self.count();
                let (body, scales) = self.body.split_at(self.body.len().checked_sub(2 * rows).ok_or("a table too short for its scales")?);
                let scales: Vec<f32> = f16s(scales).collect();
                // four 6-bit numbers to three bytes, the first in the lowest bits, each 32 above its value
                let q = body.as_chunks::<3>().0.iter().flat_map(|b| {
                    let packed = u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16);
                    (0..4).map(move |k| ((packed >> (6 * k)) & 0x3f) as i32 - 32)
                });
                let cols = total / rows;
                let out: Vec<f32> = q.take(total).enumerate().map(|(i, q)| q as f32 * scales[i / cols]).collect();
                if out.len() == total { Ok(out) } else { Err("a table shorter than its shape".into()) }
            }
            other => Err(format!("a tensor kept as \"{other}\" where numbers were wanted")),
        }
    }

    /// A five-value layer of `n` rows by `k`, for ONNX Runtime's `MatMulNBits` at 2 bits: the `lo` values and the
    /// `hi` values as two planes of `-1`, `0` and `1`, one above the other (`2n` rows), with each row's scale its
    /// `lo` or its `hi`. Multiplied together and the two halves added, it is the layer exactly.
    ///
    /// Returns the packed planes (`2n` rows of `k / 4` bytes, the first of four numbers in the lowest bits, each
    /// stored 2 above its value) and the scales (one a block of [`BLOCK`] numbers, as the operator takes them).
    pub(super) fn planes(&self) -> Result<(Vec<u8>, Vec<f32>), String> {
        let &[n, k] = self.shape.as_slice() else { return Err("a five-value layer that is not two-dimensional".into()) };
        if self.kind != "five_value" || k % BLOCK != 0 {
            return Err(format!("a layer kept as \"{}\" by {k} where five values in blocks of {BLOCK} were wanted", self.kind));
        }
        // each byte holds five base-3 codes, a row taking whole bytes: 0 is -1, 1 is 0, 2 is +1
        let per_row = k.div_ceil(5);
        let codes = self.body.get(..n * per_row).ok_or("it ends in its codes")?;
        let mut digits = Vec::with_capacity(n * k);
        for row in codes.chunks_exact(per_row) {
            let start = digits.len();
            for &byte in row {
                let mut x = byte;
                for _ in 0..5 {
                    digits.push(x % 3);
                    x /= 3;
                }
            }
            digits.truncate(start + k);
        }
        // then one bit for each code that is not 0, in order: set where it is the row's `hi`
        let nonzero = digits.iter().filter(|&&d| d != 1).count();
        let bits_at = n * per_row;
        let bits = self.body.get(bits_at..bits_at + nonzero.div_ceil(8)).ok_or("it ends in its high marks")?;
        let tables = &self.body[bits_at + bits.len()..];
        if tables.len() != 4 * n {
            return Err("its scales are not one low and one high a row".into());
        }
        let (lo, hi): (Vec<f32>, Vec<f32>) = (f16s(&tables[..2 * n]).collect(), f16s(&tables[2 * n..]).collect());
        // every number starts as 0 in both planes, stored as 2; each that is not goes into the plane of its size
        let mut packed = vec![0b1010_1010u8; 2 * n * k / 4];
        for (seen, (i, &d)) in digits.iter().enumerate().filter(|(_, d)| **d != 1).enumerate() {
            let high = bits[seen / 8] >> (seen % 8) & 1 == 1;
            let at = if high { n * k } else { 0 } + i;
            // -1 is stored as 1 and +1 as 3: the code itself, one up
            let slot = 2 * (at % 4);
            packed[at / 4] = (packed[at / 4] & !(3 << slot)) | ((d + 1) << slot);
        }
        let blocks = k / BLOCK;
        let scales = lo.iter().chain(&hi).flat_map(|&s| std::iter::repeat_n(s, blocks)).collect();
        Ok((packed, scales))
    }
}

/// How many numbers of a row share a scale in `MatMulNBits`: as the encoder's graph was made with.
pub(super) const BLOCK: usize = 128;
