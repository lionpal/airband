"""Make Phonon-2.5-English.aimodel: the encoder functions of the Core ML program, through coreai-torch.

    python -I export_aimodel.py <Phonon-2.5-English.mlpackage> <out.aimodel> [--functions 5,10,15] [--weights lut8|lut-sparse|dense]
"""
import argparse, os, sys, time

import numpy as np
import torch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from mil_to_torch import MILFunction, load_program  # noqa: E402

from coreai_torch import TorchConverter, get_decomp_table  # noqa: E402
from coreai_torch._compression._intx import UintxTensor  # noqa: E402
import coreai_torch._compression.custom_layers  # noqa: E402,F401  (registers coreai::lut_to_dense)
from coreai._compiler.dialects import coreai as core  # noqa: E402
from coreai.runtime import AIModelAssetMetadata  # noqa: E402
from coreai_torch._utils import get_operands  # noqa: E402


def lower_lut_sparse(values_map, node, loc):
    """phonon::lut_sparse_to_dense -> the same three steps Core ML stores: nonzero indices under a 1-bit mask, read
    through their palettes, made dense."""
    idx, mask, lut = get_operands(values_map, node, [0, 1, 2], loc)
    sparse_idx = core.build_sparse_with_bitmask(idx, mask, loc=loc)
    axis = core.constant(np.array(0, dtype=np.int16), loc=loc)
    values = core.lut_to_sparse_with_bitmask(sparse_idx, lut, axis, loc=loc)
    return core.sparse_with_bitmask_to_dense(values, loc=loc)


def narrow(ep):
    """The palette indices are 6-bit and the masks 1-bit: say so, as coreai-torch does for its own compressed ops."""
    specs = {s.arg.name: s for s in ep._graph_signature.input_specs}
    for node in ep.graph.nodes:
        if getattr(node.target, "name", None) and node.target.name() == "phonon::lut_sparse_to_dense":
            for arg, nbits in ((node.args[0], 6), (node.args[1], 1)):
                target = specs[arg.name].target
                t = ep.state_dict.get(target)
                if t is None:
                    t = ep.constants[target]
                    ep.constants[target] = UintxTensor.from_unpacked(t, nbits)
                else:
                    ep.state_dict[target] = UintxTensor.from_unpacked(t, nbits)
    return ep


def example_inputs(fn):
    return tuple(torch.zeros(tuple(v.shape), dtype=torch.float32) for v in fn.inputs.values())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mlpackage")
    ap.add_argument("out")
    ap.add_argument("--functions", default="5,10,15")
    ap.add_argument("--weights", default="lut8", choices=["lut8", "lut-sparse", "dense"])
    a = ap.parse_args()
    prog = load_program(a.mlpackage)
    conv = TorchConverter()
    conv.register_torch_lowering("phonon::lut_sparse_to_dense.default")(lower_lut_sparse)
    shared = {}
    for s in a.functions.split(","):
        name = f"enc_{s}s"
        fn = prog.functions[name]
        t0 = time.time()
        mod = MILFunction(fn, weights=a.weights, shared=shared).eval()
        with torch.no_grad():
            ep = torch.export.export(mod, example_inputs(fn), strict=False)
        ep = ep.run_decompositions(get_decomp_table())
        if a.weights == "lut-sparse":
            narrow(ep)
        conv.add_exported_program(ep, input_names=mod.input_names, output_names=mod.output_names, entrypoint_name=name)
        print(name, "exported in", round(time.time() - t0, 1), "s", flush=True)
    t0 = time.time()
    program = conv.to_coreai()
    print("converted in", round(time.time() - t0, 1), "s", flush=True)
    md = AIModelAssetMetadata()
    md.author = "Fermion Research (from NVIDIA Parakeet TDT 0.6B v3); converted for Airband"
    md.license = "CC-BY-4.0"
    md.model_description = "Phonon-2.5 English encoder (" + a.functions + " s functions), converted op for op from the Core ML program the app ships."
    md.creation_date = int(time.time())
    from pathlib import Path; program.save_asset(Path(a.out), md)
    print("saved", a.out)


if __name__ == "__main__":
    main()
