# Can the phone's own models run on an Android phone's GPU or NPU?

2026-12-07. Run on a PC's Android emulator (x86_64, 4 cores, Android 16, graphics drawn in software by
SwiftShader), with no real phone. What is written here as measured was measured there. What would need a
real phone is said so.

## Why

The Android app runs two models on the phone: the listening model (Phonon 2.5 English on ONNX Runtime, the
`phonon-onnx` engine) and the voice (Gradium's Phonon on `ptts`). It has to run well on ordinary Android phones,
and on Huawei phones with EMUI, which have no Google services. Running the models on the GPU or the NPU was the
question.

## What the listening model is made of

The encoder (`tools/phonon-onnx/build_encoder.py`) is 24 FastConformer layers, 1929 nodes. Its weight is in 266
`MatMulNBits` nodes: ONNX Runtime's own operator (`com.microsoft`), 2-bit for the five-value layers and 8-bit for
the rest, with activations taken to 8 bits (`accuracy_level` 4). Its input is as long as the recording (`[1,
frames, 128]`), as the core reads the recording again and again while he talks. These two facts decide which
accelerators can take it.

The ONNX Runtime the `ort` crate downloads for Android (1.31.0) has the CPU, with Arm's KleidiAI kernels for
these layers, and NNAPI. It has no XNNPACK, QNN or WebGPU.

## What each accelerator takes

| Path | Takes `MatMulNBits`? | Takes a length that varies? | Where it runs |
|---|---|---|---|
| CPU (now) | yes, 2 and 8 bits (KleidiAI on arm64) | yes | every phone |
| NNAPI | no | no ([ORT docs][nnapi-dyn]) | the vendor's driver, where there is one |
| XNNPACK | no ([ORT docs][xnnpack]) | yes | CPU only |
| QNN | no: needs a re-quantized QDQ model ([ORT docs][qnn]) | no | Snapdragon only |
| WebGPU | yes, with 2 bits since early 2026 ([source][webgpu-2bit]) | yes | any GPU with Vulkan |

NNAPI was measured. With the downloaded ONNX Runtime and the NNAPI provider in front of the CPU, ONNX Runtime
gave NNAPI 4 of the 1929 nodes (one `Range`): every other node was refused as "Dynamic shape is not supported",
or was an operator NNAPI does not have. That is ONNX Runtime's decision, made before any driver is asked, so it
is the same on every phone. On the emulator it only made loading slower:

| On the emulator | Ready in | 3.9 s of speech | 20.8 s of speech | Words |
|---|---|---|---|---|
| CPU | 7.7 s | 0.81 s | 4.3 s | right |
| NNAPI (accelerators only) | 17 to 23 s | 1.0 to 2.3 s | 4.2 to 6.0 s | right |
| NNAPI with its own CPU code | 10.6 s | 0.86 s | 4.1 s | right |

Fixing the length (padding every reading to 35 s) would let NNAPI take more, but not the `MatMulNBits` layers,
which are nearly all the work, and every short reading would cost as much as a 35 s one. Google also
deprecated NNAPI in Android 15 ([Android docs][nnapi-dep]), and Qualcomm phones expose no NNAPI driver beyond
the reference one ([one developer's test][nnapi-devices]).

QNN would mean a second model: the encoder re-quantized to Qualcomm's QDQ form (LPBQ for low-bit weights)
with a fixed length, and about 17 MB of Qualcomm libraries shipped as separate files ([sizes][qnn-sizes]).
That works only on Snapdragon and changes the model's numbers, so the words would have to be checked again.

So WebGPU is the one path that can put this model, as it is, on a GPU: ONNX Runtime's WebGPU provider runs on
Dawn, which uses Vulkan on Android. Its `MatMulNBits` kernel takes 2-bit weights through its DP4A path (ONNX
Runtime 1.25 and later; the code is in `onnxruntime/contrib_ops/webgpu/quantization/matmul_nbits.cc`).

## What was built

- `phonon-onnx-webgpu`, a feature of `airband-radio`: the encoder is made on the GPU through WebGPU, tried once on
  a second of quiet, and made on the CPU if either fails. A phone without Vulkan, or whose driver fails, reads
  as it does today. The CPU stays the default.
- `scripts/build-onnxruntime-android.sh`: ONNX Runtime 1.31.0 built from source for Android with WebGPU (Dawn
  linked in whole), for both ABIs, about 40 minutes each.
- `scripts/build-android.sh` links that build when `ORT_WEBGPU` names it.

On the emulator, the WebGPU build found no adapter (Dawn takes no software Vulkan, and asking it for its
fallback adapter found none either), fell back to the CPU, and heard every word right. That checks the
fallback. It does not check the GPU itself.

## Size

`libairband_radio.so` built by `scripts/build-android.sh --core` both ways, stripped as the app is packed, and
compressed with gzip -9 as a stand-in for a store's download:

| | arm64-v8a stripped | compressed | x86_64 stripped | compressed |
|---|---|---|---|---|
| now (downloaded ONNX Runtime) | 38.2 MB | 13.8 MB | 42.2 MB | 15.2 MB |
| with WebGPU (Dawn in it) | 51.3 MB | 18.5 MB | 56.4 MB | 19.9 MB |
| more | +13.1 MB | +4.7 MB | +14.3 MB | +4.7 MB |

The app keeps its libraries uncompressed in the APK (`useLegacyPackaging = false`), so a phone gives about 13 MB
more of its storage to it, and a download from a store that splits by ABI is about 5 MB larger.

## The voice

`ptts` runs on `xn`, Gradium's tensor library. `xn` has a Vulkan backend (`ptts`'s `vulkan` feature) and a WebGPU
one, but they take only f32 weights. The phone's voice is the q8 model (64 MB), which runs only on the CPU, and
an f32 one would be about four times the download. It is a 31M-parameter model run step by step, the kind
where a GPU's cost of starting each step tends to outweigh what it saves. Not measured: worth trying on a real
phone only if the voice is found too slow on the CPU.

## Huawei

- EMUI (Android): no source was found for an NNAPI driver that reaches the Kirin NPU or GPU, and NNAPI would
  not take this graph anyway (above). The Kirin NPU is reached through HiAI Foundation (the HiAI DDK), whose
  native libraries are bundled in the app and loaded from C++, the way MindSpore Lite's Kirin backend uses it
  ([MindSpore Lite][ms-npu]). That would mean converting the model to HiAI's own form, with fixed lengths. A
  Kirin GPU (Mali or Maleoon) is reached through Vulkan, so WebGPU applies there as on any phone.
- HarmonyOS NEXT (HarmonyOS 5 and 6) runs no Android apps. The core would need its own build for
  `aarch64-unknown-linux-ohos`, called from ArkTS through N-API (the `napi-ohos` crates). The NPU there is
  reached through MindSpore Lite or Neural Network Runtime (NNRt), both C APIs, with the model converted to
  their own form. There is no official ONNX Runtime for it.

## What needs a real phone

- Whether WebGPU gets an adapter on real Adreno, Mali, Xclipse, Immortalis and Maleoon drivers, whether its
  2-bit kernel gives the right words there, and how fast it is against the CPU. The 2-bit kernel is new and
  untested on phones as far as could be found. No published number for Parakeet or FastConformer on a phone
  GPU was found, so there is no expected speedup to quote.
- How much longer loading takes on the GPU (compiling the shaders), and how much memory it holds.
- Then whether the GPU should be the default for every phone, or only for those where it was faster when
  first loaded.

[nnapi-dyn]: https://onnxruntime.ai/docs/tutorials/mobile/helpers/make-dynamic-shape-fixed.html
[xnnpack]: https://onnxruntime.ai/docs/execution-providers/Xnnpack-ExecutionProvider.html
[qnn]: https://onnxruntime.ai/docs/execution-providers/QNN-ExecutionProvider.html
[webgpu-2bit]: https://dev.to/hector_lxm/bringing-2-bit-quantization-to-onnx-runtimes-webgpu-backend-33cj
[nnapi-dep]: https://developer.android.com/ndk/guides/neuralnetworks/migration-guide
[nnapi-devices]: https://github.com/m96-chan/DroidRunner/issues/4
[qnn-sizes]: https://dev.to/jdshah/what-i-learned-getting-an-npu-to-actually-initialize-six-silent-failures-oa1
[ms-npu]: https://www.mindspore.cn/lite/docs/en/master/advanced/third_party/npu_info.html
