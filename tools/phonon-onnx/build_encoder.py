# The encoder of Phonon-2.5 English (Fermion Research's FastConformer, 24 layers, from NVIDIA's Parakeet TDT 0.6B v3)
# written op by op as an ONNX graph for the core's `phonon-onnx` engine (crates/airband-radio/src/engines/phonon_onnx.rs):
#
#   python build_encoder.py <Phonon-2.5-English folder> <model.fermion> encoder.onnx
#
# The first is a download of https://huggingface.co/FermionResearch/Phonon-2.5-English (for its fermion_container.py,
# which reads the second, unpacked from its phonon-2.5-en.bps.tar.zst). Needs numpy and onnx.
#
# Every number of the model is kept as it is. The 264 five-value layers (0, +-lo, +-hi a row) become two planes of
# -1, 0 and 1, one for the lo values and one for the hi, in one MatMulNBits at 2 bits with each row's lo or hi as its
# scale, and the halves added: exactly the layer. Those planes are left out of the file (the engine makes them from
# model.fermion as it loads, so they are downloaded once); everything else is in it. Activations are taken to 8 bits
# inside MatMulNBits (accuracy_level 4): over 146 LibriSpeech clips its words were those of the reference in
# transformers, at the same error, and it reads 3 to 6 times faster than at full precision.
#
#   --full     put the planes in the file too, to run it alone (checking it against the reference)
#   --dump     also give each layer's output, to compare layer by layer
#   --acc 0    full precision activations
import argparse, sys
import numpy as np
import onnx
from onnx import helper as h, TensorProto as TP, numpy_helper as nh

ap = argparse.ArgumentParser()
ap.add_argument('fermion_py')
ap.add_argument('container')
ap.add_argument('out')
ap.add_argument('--acc', type=int, default=4)
ap.add_argument('--full', action='store_true')
ap.add_argument('--dump', action='store_true')
a = ap.parse_args()
# as the engine makes the planes (fermion.rs): 2 bits, scales a block of 128
a.block, a.external, a.layers = 128, not a.full, 24

sys.path.insert(0, a.fermion_py)
from fermion_container import read_container

tensors, index, raw = read_container(a.container, with_raw=True)
kinds = {e['n']: e['k'] for e in index}

nodes, inits, outputs_extra = [], [], []
_n = [0]
def name(p):
    _n[0] += 1
    return f'{p}_{_n[0]}'
def const(arr, nm=None):
    nm = nm or name('c')
    inits.append(nh.from_array(np.asarray(arr), nm))
    return nm
def op(t, ins, attrs=None, out=None, domain=None, n_out=1):
    outs = [out or name(t)] if n_out == 1 else [name(t) for _ in range(n_out)]
    nodes.append(h.make_node(t, ins, outs, domain=domain, **(attrs or {})))
    return outs[0] if n_out == 1 else outs
def f32(k):
    return np.ascontiguousarray(tensors[k].astype(np.float32))

def i64(*v):
    return const(np.array(v, dtype=np.int64))

def pack(q, bits):
    # q: uint codes [N, K] already offset (0..2^bits-1); -> [N, K/block, block*bits/8], element 0 in the low bits
    N, K = q.shape
    bs = a.block
    per = 8 // bits
    q = q.reshape(N, K // per, per).astype(np.uint16)
    b = np.zeros((N, K // per), dtype=np.uint16)
    for i in range(per):
        b |= q[:, :, i] << (bits * i)
    return b.astype(np.uint8).reshape(N, K // bs, bs * bits // 8)

def linear(x, key, bias=None):
    """x [1,T,K] -> [1,T,N] for the layer `key` of N rows by K: a five-value layer, or a table of 6-bit integers."""
    kind = kinds.get(key) or kinds.get(key + '.weight')
    rec = raw.get(key) or raw.get(key + '.weight')
    w = tensors[key + '.weight'] if key + '.weight' in tensors else tensors[key]
    N, K = w.reshape(w.shape[0], -1).shape
    nb = K // a.block
    if kind == 'five_value':
        sign, is_hi = rec['sign'], rec['is_hi']
        if a.external:
            # made by the engine as it loads (Record::planes in fermion.rs), by these names
            B, S = key + '.planes', key + '.scales'
        else:
            planes = np.concatenate([np.where(is_hi, 0, sign), np.where(is_hi, sign, 0)], 0)
            B = const(pack((planes + 2).astype(np.uint8), 2))
            S = const(np.repeat(np.concatenate([rec['lo'], rec['hi']]).astype(np.float32), nb))
        y2 = op('MatMulNBits', [x, B, S], dict(K=K, N=2 * N, bits=2, block_size=a.block, accuracy_level=a.acc), domain='com.microsoft')
        # [1,T,2N] -> [1,T,2,N]: the lo half and the hi half added
        y = op('ReduceSum', [op('Reshape', [y2, i64(1, -1, 2, N)]), i64(2)], dict(keepdims=0))
    else:
        # a 6-bit table at 8 bits, with its own scale a row: exact
        assert kind == 'int6', key
        q, s = rec['q'].reshape(N, K).astype(np.int32), rec['scale'].astype(np.float32)
        y = op('MatMulNBits', [x, const(pack((q + 128).astype(np.uint8), 8)), const(np.repeat(s, nb))], dict(K=K, N=N, bits=8, block_size=a.block, accuracy_level=a.acc), domain='com.microsoft')
    if bias is not None:
        y = op('Add', [y, const(f32(bias))])
    return y

def layernorm(x, p):
    return op('LayerNormalization', [x, const(f32(p + '.weight')), const(f32(p + '.bias'))], dict(axis=-1, epsilon=1e-5))

def silu(x):
    return op('Mul', [x, op('Sigmoid', [x])])

# input: normalised log-mel [1, T, 128]
x = 'features'
h_ = op('Unsqueeze', [x, i64(1)])  # [1,1,T,128]
sub = 'encoder.subsampling.layers.'
h_ = op('Relu', [op('Conv', [h_, const(f32(sub + '0.weight')), const(f32(sub + '0.bias'))], dict(kernel_shape=[3, 3], strides=[2, 2], pads=[1, 1, 1, 1]))])
for dw, pw in ((2, 3), (5, 6)):
    h_ = op('Conv', [h_, const(f32(sub + f'{dw}.weight')), const(f32(sub + f'{dw}.bias'))], dict(kernel_shape=[3, 3], strides=[2, 2], pads=[1, 1, 1, 1], group=256))
    h_ = op('Conv', [h_, const(f32(sub + f'{pw}.weight')), const(f32(sub + f'{pw}.bias'))], dict(kernel_shape=[1, 1]))
    h_ = op('Relu', [h_])
# [1,256,T',16] -> [1,T',256,16] -> [1,T',4096]
h_ = op('Reshape', [op('Transpose', [h_], dict(perm=[0, 2, 1, 3])), i64(1, -1, 4096)])
h_ = linear(h_, 'encoder.subsampling.linear', 'encoder.subsampling.linear.bias')

# relative positions T'-1 .. -(T'-1), sin and cos interleaved: [1, 2T'-1, 1024]
shape = op('Shape', [h_])
T = op('Slice', [shape, i64(1), i64(2)])  # [1] int64
Tf = op('Cast', [T], dict(to=TP.FLOAT))
start = op('Sub', [Tf, const(np.array([1.0], np.float32))])
stop = op('Neg', [Tf])
pos = op('Range', [op('Squeeze', [start]), op('Squeeze', [stop]), const(np.array(-1.0, np.float32))])
inv_freq = (1.0 / (10000.0 ** (np.arange(0, 1024, 2, dtype=np.float32) / 1024))).astype(np.float32)
freqs = op('Mul', [op('Unsqueeze', [pos, i64(1)]), const(inv_freq[None, :])])  # [P,512]
pe = op('Concat', [op('Unsqueeze', [op('Sin', [freqs]), i64(2)]), op('Unsqueeze', [op('Cos', [freqs]), i64(2)])], dict(axis=2))
pe = op('Reshape', [pe, i64(1, -1, 1024)])

scale = np.float32(128 ** -0.5)
for L in range(a.layers):
    p = f'encoder.layers.{L}.'
    res = h_
    ff = linear(silu(linear(layernorm(h_, p + 'norm_feed_forward1'), p + 'feed_forward1.linear1')), p + 'feed_forward1.linear2')
    h_ = op('Add', [res, op('Mul', [ff, const(np.array(0.5, np.float32))])])
    # attention
    xn = layernorm(h_, p + 'norm_self_att')
    def heads(t):  # [1,T,1024] -> [1,8,T,128]
        return op('Transpose', [op('Reshape', [t, i64(1, -1, 8, 128)])], dict(perm=[0, 2, 1, 3]))
    q = heads(linear(xn, p + 'self_attn.q_proj'))
    k = heads(linear(xn, p + 'self_attn.k_proj'))
    v = heads(linear(xn, p + 'self_attn.v_proj'))
    qu = op('Add', [q, const(f32(p + 'self_attn.bias_u').reshape(1, 8, 1, 128))])
    qv = op('Add', [q, const(f32(p + 'self_attn.bias_v').reshape(1, 8, 1, 128))])
    rk = op('Transpose', [op('Reshape', [linear(pe, p + 'self_attn.relative_k_proj'), i64(1, -1, 8, 128)])], dict(perm=[0, 2, 3, 1]))  # [1,8,128,P]
    bd = op('MatMul', [qv, rk])  # [1,8,T,P]
    # rel shift: pad one on the left of the last axis, view as [1,8,P+1,T], drop the first row, view [1,8,T,P], keep T
    bd = op('Pad', [bd, i64(0, 0, 0, 1, 0, 0, 0, 0)])
    bd = op('Reshape', [bd, op('Concat', [i64(1, 8, -1), T], dict(axis=0))])
    bd = op('Slice', [bd, i64(1), i64(2 ** 62), i64(2)])
    bd = op('Reshape', [bd, op('Concat', [i64(1, 8), T, i64(-1)], dict(axis=0))])
    bd = op('Slice', [bd, i64(0), T, i64(3)])
    ac = op('MatMul', [qu, op('Transpose', [k], dict(perm=[0, 1, 3, 2]))])
    sc = op('Mul', [op('Add', [ac, bd]), const(np.array(scale, np.float32))])
    att = op('MatMul', [op('Softmax', [sc], dict(axis=-1)), v])  # [1,8,T,128]
    att = op('Reshape', [op('Transpose', [att], dict(perm=[0, 2, 1, 3])), i64(1, -1, 1024)])
    h_ = op('Add', [h_, linear(att, p + 'self_attn.o_proj')])
    # convolution
    c = linear(layernorm(h_, p + 'norm_conv'), p + 'conv.pointwise_conv1')  # [1,T,2048]
    ca, cb = op('Split', [c, i64(1024, 1024)], dict(axis=2), n_out=2)
    c = op('Mul', [ca, op('Sigmoid', [cb])])
    c = op('Transpose', [c], dict(perm=[0, 2, 1]))  # [1,1024,T]
    # depthwise conv with the batch norm folded in
    dw = f32(p + 'conv.depthwise_conv.weight')  # [1024,1,9]
    g, b_, m, var = (f32(p + 'conv.norm.' + n) for n in ('weight', 'bias', 'running_mean', 'running_var'))
    s = g / np.sqrt(var + 1e-5)
    c = op('Conv', [c, const((dw * s[:, None, None]).astype(np.float32)), const((b_ - m * s).astype(np.float32))], dict(kernel_shape=[9], pads=[4, 4], group=1024))
    c = op('Transpose', [silu(c)], dict(perm=[0, 2, 1]))
    h_ = op('Add', [h_, linear(c, p + 'conv.pointwise_conv2')])
    res = h_
    ff = linear(silu(linear(layernorm(h_, p + 'norm_feed_forward2'), p + 'feed_forward2.linear1')), p + 'feed_forward2.linear2')
    h_ = op('Add', [res, op('Mul', [ff, const(np.array(0.5, np.float32))])])
    h_ = layernorm(h_, p + 'norm_out')
    if a.dump:
        outputs_extra.append(op('Identity', [h_], out=f'layer{L}'))

op('Identity', [h_], out='encoded')
out = linear(h_, 'encoder_projector', 'encoder_projector.bias')
op('Identity', [out], out='projected')

graph = h.make_graph(nodes, 'phonon_encoder', [h.make_tensor_value_info('features', TP.FLOAT, [1, 'frames', 128])],
                     [h.make_tensor_value_info('projected', TP.FLOAT, [1, 'steps', 640])] + ([h.make_tensor_value_info('encoded', TP.FLOAT, [1, 'steps', 1024])] + [h.make_tensor_value_info(o, TP.FLOAT, None) for o in outputs_extra] if a.dump else []),
                     initializer=inits)
model = h.make_model(graph, opset_imports=[h.make_opsetid('', 17), h.make_opsetid('com.microsoft', 1)], ir_version=8, producer_name='airband')
size = sum(len(i.raw_data) for i in inits)
print(f'{len(nodes)} nodes, {len(inits)} initializers, {size/1e6:.1f} MB')
onnx.save(model, a.out, save_as_external_data=size > 1.9e9, location=a.out.split('\\')[-1].split('/')[-1] + '.data')
