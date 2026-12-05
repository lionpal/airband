//! The encoder's graph is fetched without its largest numbers, which are made from `model.fermion` as it loads
//! ([`super::fermion::Record::planes`]): the download is the phone's own numbers once, not twice. They are put
//! into the graph here, as protobuf allows: a message's repeated field may be written in any number of pieces,
//! so each is added to the end of the graph's message as one more initializer.

/// A tensor to add to the graph: its name, its shape, its ONNX element type and its bytes as they are in memory.
pub(super) struct Initializer {
    pub(super) name: String,
    pub(super) dims: Vec<usize>,
    pub(super) element: i32,
    pub(super) raw: Vec<u8>,
}

/// ONNX's numbers for the element types used here.
pub(super) const FLOAT: i32 = 1;
pub(super) const UINT8: i32 = 2;

/// `model` (a whole ONNX model) with `more` added to its graph's initializers.
pub(super) fn with_initializers(model: &[u8], more: &[Initializer]) -> Result<Vec<u8>, String> {
    let mut extra = Vec::new();
    for t in more {
        let mut tensor = Vec::with_capacity(t.raw.len() + t.name.len() + 64);
        for &d in &t.dims {
            key(&mut tensor, 1, 0);
            varint(&mut tensor, d as u64);
        }
        key(&mut tensor, 2, 0);
        varint(&mut tensor, t.element as u64);
        bytes(&mut tensor, 8, t.name.as_bytes());
        bytes(&mut tensor, 9, &t.raw);
        // GraphProto.initializer
        bytes(&mut extra, 5, &tensor);
    }
    // the model's own fields as they are, its graph last with the new initializers after its own
    let mut out = Vec::with_capacity(model.len() + extra.len() + 16);
    let mut graph: Option<&[u8]> = None;
    let mut at = 0;
    while at < model.len() {
        let start = at;
        let k = read_varint(model, &mut at)?;
        let (field, wire) = (k >> 3, k & 7);
        match wire {
            0 => {
                read_varint(model, &mut at)?;
            }
            1 => at += 8,
            2 => {
                let len = read_varint(model, &mut at)? as usize;
                let body = model.get(at..at + len).ok_or("the graph file ends early")?;
                at += len;
                if field == 7 {
                    graph = Some(body);
                    continue;
                }
            }
            5 => at += 4,
            _ => return Err("the graph file is not an ONNX model".into()),
        }
        out.extend_from_slice(model.get(start..at).ok_or("the graph file ends early")?);
    }
    let graph = graph.ok_or("the graph file has no graph")?;
    key(&mut out, 7, 2);
    varint(&mut out, (graph.len() + extra.len()) as u64);
    out.extend_from_slice(graph);
    out.extend_from_slice(&extra);
    Ok(out)
}

fn key(out: &mut Vec<u8>, field: u64, wire: u64) {
    varint(out, (field << 3) | wire);
}

fn bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
    key(out, field, 2);
    varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varint(b: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*at).ok_or("the graph file ends early")?;
        *at += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Ok(v);
        }
    }
    Err("the graph file is not an ONNX model".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tensor_is_added_to_the_graph_and_everything_else_is_kept() {
        // ir_version 8, a graph holding only its name "g", opset 17
        let mut model = vec![0x08, 0x08];
        bytes(&mut model, 7, &[0x12, 0x01, b'g']);
        bytes(&mut model, 8, &[0x10, 0x11]);
        let out = with_initializers(&model, &[Initializer { name: "w".into(), dims: vec![2, 300], element: UINT8, raw: vec![7; 600] }]).unwrap();
        // the fields outside the graph, as they were
        assert_eq!(&out[..2], &[0x08, 0x08]);
        assert_eq!(&out[2..6], &[0x42, 0x02, 0x10, 0x11]);
        // the graph: its own name, then the initializer
        let mut at = 6;
        assert_eq!(read_varint(&out, &mut at).unwrap(), (7 << 3) | 2);
        let len = read_varint(&out, &mut at).unwrap() as usize;
        assert_eq!(at + len, out.len());
        assert_eq!(&out[at..at + 3], &[0x12, 0x01, b'g']);
        at += 3;
        assert_eq!(read_varint(&out, &mut at).unwrap(), (5 << 3) | 2);
        let tensor_len = read_varint(&out, &mut at).unwrap() as usize;
        let tensor = &out[at..at + tensor_len];
        // dims 2 and 300 (two bytes as a varint), the type, the name, the 600 bytes
        assert_eq!(&tensor[..7], &[0x08, 0x02, 0x08, 0xac, 0x02, 0x10, 0x02]);
        assert_eq!(&tensor[7..10], &[0x42, 0x01, b'w']);
        assert_eq!(&tensor[10..13], &[0x4a, 0xd8, 0x04]);
        assert_eq!(tensor.len(), 13 + 600);
    }
}
