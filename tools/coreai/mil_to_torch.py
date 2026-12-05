"""The Phonon listening model's encoder, read from its Core ML program (MIL) and run as a PyTorch module, op for op,
so that Core AI's own converter (coreai-torch) can make a .aimodel of exactly what the app runs today.

Every op in the program is one of a small set (linear, conv, layer_norm, matmul, softmax, ...); each is written here
the way MIL defines it. The weights are the program's own, exactly, in one of three forms:
  lut8        each entry an 8-bit index into its group's palette, which gains a zero (612 MB): what the app uses
  lut-sparse  as Core ML stores them, 6-bit palettes over the nonzero half and a 1-bit mask (303 MB): Core AI
              keeps it but opened it on every run (30 s and more a window on an M4)
  dense       plain float16 (1.1 GB a function), to check the others against
"""

import numpy as np
import torch
import torch.nn.functional as F
from coremltools.converters.mil.mil import types as miltypes

TORCH_DTYPE = {"fp16": torch.float16, "fp32": torch.float32, "int32": torch.int32}


@torch.library.custom_op("phonon::lut_sparse_to_dense", mutates_args=())
def lut_sparse_to_dense(indices: torch.Tensor, mask: torch.Tensor, lut: torch.Tensor) -> torch.Tensor:
    """MIL's constexpr_lut_to_sparse then constexpr_sparse_to_dense: palette indices of the nonzero entries (row
    major), which entries are nonzero, and the palettes (`lut`, [groups along each axis..., entries, 1])."""
    shape = mask.shape
    dense = torch.zeros(shape, dtype=lut.dtype)
    nz = mask.bool().nonzero(as_tuple=False)
    # the palette each nonzero entry reads: its group along every axis
    group = []
    for axis in range(len(shape)):
        size = shape[axis] // lut.shape[axis]
        group.append(nz[:, axis] // size)
    values = lut[tuple(group) + (indices.long(), torch.zeros_like(indices, dtype=torch.long))]
    dense[mask.bool()] = values
    return dense


@lut_sparse_to_dense.register_fake
def _(indices, mask, lut):
    return torch.empty(mask.shape, dtype=lut.dtype)


def _val(var):
    v = var.val
    if isinstance(v, np.ndarray):
        return v
    if isinstance(v, (np.generic,)):
        return v.item()
    return v


class MILFunction(torch.nn.Module):
    """One function of a MIL program, as a module whose forward takes its inputs by name, in the program's order."""

    def __init__(self, function, weights="lut-sparse", shared=None):
        super().__init__()
        self.input_names = list(function.inputs.keys())
        self.output_names = [o.name for o in function.outputs]
        self.steps = []          # (op_type, {param: ("var", name) | ("const", value)}, [outputs])
        self.weights = weights
        # buffers shared by name across functions (the same weight, the same blob)
        self._shared = shared if shared is not None else {}
        self._buffers_by_var = {}
        consts = {}
        pending_lut = {}
        for op in function.operations:
            if op.op_type == "const":
                consts[op.outputs[0].name] = _val(op.outputs[0])
                continue
            if op.op_type == "constexpr_lut_to_sparse":
                mask_out, nz_out = op.outputs
                pending_lut[nz_out.name] = op
                continue
            if op.op_type == "constexpr_sparse_to_dense":
                lut_op = pending_lut[op.nonzero_data.name]
                name = op.outputs[0].name
                if weights == "dense":
                    mask, nz = lut_op.materialized_val_inference()
                    dense = np.zeros(mask.shape, dtype=np.float16)
                    dense[mask.astype(bool)] = nz
                    self._buffer(name, dense)
                elif weights == "lut8":
                    # the same values, every entry an 8-bit index into its group's palette, which gains a zero:
                    # Core AI runs a palette on the Neural Engine, not a sparse mask under one
                    mask = lut_op.indices_mask.val.astype(bool)
                    lut = lut_op.lut.val.astype(np.float16)
                    assert lut.shape[-2] < 256 and lut.shape[-1] == 1, lut.shape
                    zero = lut.shape[-2]
                    idx = np.full(mask.shape, zero, dtype=np.uint8)
                    idx[mask] = lut_op.indices_nonzero_data.val.astype(np.uint8)
                    wide = np.zeros(lut.shape[:-2] + (256, 1), dtype=np.float16)
                    wide[..., :zero, :] = lut
                    self._buffer(name + "__idx", idx)
                    self._buffer(name + "__lut", wide)
                    self.steps.append(("lut_sparse", {"name": ("const", name)}, [name]))
                else:
                    self._buffer(name + "__idx", lut_op.indices_nonzero_data.val.astype(np.uint8))
                    self._buffer(name + "__mask", lut_op.indices_mask.val.astype(np.uint8))
                    self._buffer(name + "__lut", lut_op.lut.val.astype(np.float16))
                    self.steps.append(("lut_sparse", {"name": ("const", name)}, [name]))
                continue
            params = {}
            for k, v in op.inputs.items():
                if isinstance(v, (list, tuple)):
                    raise NotImplementedError(f"{op.op_type}: list input {k}")
                if v.op is not None and v.op.op_type == "const" or (v.val is not None and v.name in consts):
                    val = consts.get(v.name, _val(v))
                    if isinstance(val, np.ndarray) and val.dtype in (np.float16, np.float32) and val.size > 1:
                        self._buffer(v.name, val)
                        params[k] = ("var", v.name)
                    else:
                        params[k] = ("const", val.tolist() if isinstance(val, np.ndarray) else val)
                else:
                    params[k] = ("var", v.name)
            self.steps.append((op.op_type, params, [o.name for o in op.outputs]))

    def _buffer(self, var_name, array):
        if var_name in self._buffers_by_var:
            return
        key = "w_" + str(len(self._shared))
        if var_name in self._shared:
            t = self._shared[var_name]
        else:
            t = torch.from_numpy(np.ascontiguousarray(array))
            self._shared[var_name] = t
        key = "b" + str(len(self._buffers_by_var))
        # coreai-torch finds a palette's parts by these words in their names
        if var_name.endswith("__idx"):
            key += "_indices"
        elif var_name.endswith("__lut"):
            key += "_lut"
        self.register_buffer(key, t)
        self._buffers_by_var[var_name] = key

    def _get(self, env, spec):
        kind, v = spec
        if kind == "const":
            return v
        if v in env:
            return env[v]
        return getattr(self, self._buffers_by_var[v])

    def forward(self, *args):
        env = dict(zip(self.input_names, args))
        for op_type, params, outs in self.steps:
            p = {k: self._get(env, s) for k, s in params.items()}
            r = getattr(self, "op_" + op_type)(**p)
            if isinstance(r, (list, tuple)):
                for name, t in zip(outs, r):
                    env[name] = t
            else:
                env[outs[0]] = r
        out = tuple(env[n] for n in self.output_names)
        return out[0] if len(out) == 1 else out

    # ---- ops, as MIL defines them ----
    def op_lut_sparse(self, name):
        b = self._buffers_by_var
        if self.weights == "dense":
            return getattr(self, b[name])
        if self.weights == "lut8":
            return torch.ops.coreai.lut_to_dense(getattr(self, b[name + "__idx"]), getattr(self, b[name + "__lut"]), 0)
        return torch.ops.phonon.lut_sparse_to_dense(getattr(self, b[name + "__idx"]), getattr(self, b[name + "__mask"]), getattr(self, b[name + "__lut"]))

    def op_cast(self, x, dtype):
        return x.to(TORCH_DTYPE[dtype])

    def op_transpose(self, x, perm):
        return x.permute(*perm)

    def op_expand_dims(self, x, axes):
        for a in sorted(axes):
            x = x.unsqueeze(a)
        return x

    def op_reshape(self, x, shape):
        return x.reshape(*shape)

    def op_relu(self, x):
        return F.relu(x)

    def op_silu(self, x):
        return F.silu(x)

    def op_sigmoid(self, x):
        return torch.sigmoid(x)

    def op_softmax(self, x, axis):
        return torch.softmax(x, dim=axis)

    def op_add(self, x, y):
        return x + y

    def op_mul(self, x, y):
        return x * y

    def op_linear(self, x, weight, bias=None):
        return F.linear(x, weight, bias)

    def op_matmul(self, x, y, transpose_x=False, transpose_y=False):
        if transpose_x:
            x = x.transpose(-1, -2)
        if transpose_y:
            y = y.transpose(-1, -2)
        return torch.matmul(x, y)

    def op_layer_norm(self, x, axes, gamma=None, beta=None, epsilon=1e-5):
        assert list(axes) == [-1], axes
        return F.layer_norm(x, (x.shape[-1],), gamma, beta, float(epsilon))

    def op_split(self, x, axis, split_sizes=None, num_splits=None):
        if split_sizes is not None:
            return torch.split(x, list(split_sizes), dim=axis)
        return torch.chunk(x, num_splits, dim=axis)

    def op_pad(self, x, pad, mode="constant", constant_val=0.0):
        assert mode == "constant"
        # MIL: [before_0, after_0, before_1, after_1, ...]; torch: from the last axis back
        pairs = [pad[i:i + 2] for i in range(0, len(pad), 2)]
        flat = []
        for before, after in reversed(pairs):
            flat += [before, after]
        return F.pad(x, flat, mode="constant", value=float(constant_val))

    def op_slice_by_index(self, x, begin, end, end_mask=None, begin_mask=None, stride=None, squeeze_mask=None):
        idx = []
        n = x.dim()
        for d in range(n):
            b = 0 if (begin_mask and begin_mask[d]) else begin[d]
            e = x.shape[d] if (end_mask and end_mask[d]) else end[d]
            s = stride[d] if stride else 1
            if squeeze_mask and squeeze_mask[d]:
                idx.append(b)
            else:
                idx.append(slice(b, e, s))
        return x[tuple(idx)]

    def op_conv(self, x, weight, bias=None, strides=None, pad_type="valid", pad=None, dilations=None, groups=1):
        nd = weight.dim() - 2
        if pad_type == "valid":
            pad = [0] * (2 * nd)
        assert pad_type in ("custom", "valid"), pad_type
        # MIL custom pad: [before, after] for each spatial axis
        pairs = [pad[i:i + 2] for i in range(0, len(pad), 2)]
        if all(a == b for a, b in pairs):
            padding = [a for a, _ in pairs]
        else:
            flat = []
            for before, after in reversed(pairs):
                flat += [before, after]
            x = F.pad(x, flat)
            padding = [0] * nd
        conv = F.conv1d if nd == 1 else F.conv2d
        return conv(x, weight, bias, stride=list(strides), padding=padding, dilation=list(dilations), groups=groups)


def load_program(pkg):
    import coremltools as ct
    from coremltools.converters.mil.frontend.milproto.load import load

    spec = ct.utils.load_spec(pkg)
    return load(spec, specification_version=spec.specificationVersion, file_weights_dir=pkg + "/Data/com.apple.CoreML/weights")
