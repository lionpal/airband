"""The same recordings heard through the two paths: Core ML (as the app does now) and the .aimodel through Core AI.
Same mel, same masks, same decoder (PhononCoreML's own Python runner, its `python/` folder, named by PHONON_PY);
only the encoder differs. Prints both transcripts, whether they match, and the largest encoder difference per
window. The recordings are 16 kHz 16-bit mono (`say -o x.wav --data-format=LEI16@16000 --channels=1 "..."`).

    PHONON_PY=<phonon-coreml>/python python -I compare_paths.py <model folder> <aimodel> <wav>... [--units default|ne|cpu|gpu]

Times printed here are not the phone's: Core AI from Python on a Mac ran even a plain stack of linears at CPU
speed (tools/phonon-live.sh measures the app's own Swift path instead).
"""
import argparse, asyncio, os, sys, time, wave
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("PHONON_PY", os.path.join(HERE, "phonon_py")))
sys.path.insert(0, HERE)
from phonon_coreml import Phonon2CoreML  # noqa: E402
from coreai.authoring import AIModelAsset  # noqa: E402
from coreai.runtime import NDArray, SpecializationOptions, ComputeUnitKind  # noqa: E402


def read_wav(p):
    with wave.open(p) as w:
        return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768


class Recorder(Phonon2CoreML):
    """Core ML, keeping each encoder run's inputs and output."""
    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.runs = []

    def prog(self, s):
        p = super().prog(s)
        outer = self

        class P:
            def predict(self, feed):
                r = p.predict(feed)
                outer.runs.append((s, {k: v.copy() for k, v in feed.items()}, np.asarray(r["enc"], np.float32)))
                return r
        return P()


class CoreAIEncoder(Phonon2CoreML):
    """The same runner with the encoder run by Core AI."""
    def __init__(self, bundle, fns, loop):
        super().__init__(bundle, "CPU_ONLY")
        self.fns = fns
        self.loop = loop
        self.runs = []

    def prog(self, s):
        fn = self.fns[int(s)]
        outer = self

        class P:
            def predict(self, feed):
                inputs = {k: NDArray(data=np.ascontiguousarray(v)) for k, v in feed.items() if k in fn.desc.input_names}
                t0 = time.perf_counter()
                out = outer.loop.run_until_complete(fn(inputs=inputs, state={}))
                enc = np.asarray(out["enc"].numpy(), np.float32)
                outer.runs.append((s, feed, enc, time.perf_counter() - t0))
                return {"enc": enc}
        return P()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bundle")
    ap.add_argument("aimodel")
    ap.add_argument("wavs", nargs="+")
    ap.add_argument("--units", default="default", choices=["default", "ne", "cpu", "gpu"])
    ap.add_argument("--coreml", default="CPU_AND_NE")
    a = ap.parse_args()
    loop = asyncio.new_event_loop()
    opts = {"default": None, "cpu": SpecializationOptions.cpu_only(),
            "ne": SpecializationOptions.from_preferred_compute_unit_kind(compute_unit_kind=ComputeUnitKind.neural_engine()),
            "gpu": SpecializationOptions.from_preferred_compute_unit_kind(compute_unit_kind=ComputeUnitKind.gpu())}[a.units]
    asset = AIModelAsset.load(a.aimodel)
    t0 = time.perf_counter()
    ctx = asset.executable(specialization_options=opts)
    model = loop.run_until_complete(ctx.__aenter__())
    print(f"Core AI ({a.units}): loaded and specialized in {time.perf_counter() - t0:.1f} s")
    fns = {}
    for name in ["enc_5s", "enc_10s", "enc_15s"]:
        t0 = time.perf_counter()
        fns[int(name[4:-1])] = model.load_function(name)
        print(f"  {name}: load_function {time.perf_counter() - t0:.2f} s")
    # the phone's rule: one window up to just under 15 s, longer ones in windows of the 15 s encoder
    import phonon_coreml
    plan = phonon_coreml.plan_windows
    phonon_coreml.plan_windows = lambda w: plan(w, single_shot_max_s=15 - 400 / 16000)
    ai = CoreAIEncoder(a.bundle, fns, loop)
    ai.functions = sorted(fns)
    t0 = time.perf_counter()
    cm = Recorder(a.bundle, a.coreml)
    cm.functions = [s for s in cm.functions if s <= 15]
    same_all = True
    for p in a.wavs:
        w = read_wav(p)
        cm.runs.clear(); ai.runs.clear()
        tc = time.perf_counter(); rc = cm.transcribe(w)["text"]; tc = time.perf_counter() - tc
        ta = time.perf_counter(); ra = ai.transcribe(w)["text"]; ta = time.perf_counter() - ta
        same = rc == ra
        same_all &= same
        print(f"\n{os.path.basename(p)} ({len(w) / 16000:.1f} s): {'SAME' if same else 'DIFFERENT'}  Core ML {tc:.2f} s, Core AI {ta:.2f} s")
        print("  Core ML:", rc)
        print("  Core AI:", ra)
        for (s, feed, ref), (s2, _, out, dt) in zip(cm.runs, ai.runs):
            n3 = int((feed["kmask"][0, 0, 0] == 0).sum())
            d = np.abs(out[0, :n3] - ref[0, :n3])
            print(f"  window {s}s fn: frames {n3}, max |diff| {d.max():.4f}, mean |diff| {d.mean():.5f}, |enc| mean {np.abs(ref[0, :n3]).mean():.4f}, Core AI run {dt * 1000:.0f} ms")
    print("\nall transcripts the same:", same_all)
    loop.run_until_complete(ctx.__aexit__(None, None, None))


if __name__ == "__main__":
    main()
