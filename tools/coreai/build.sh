#!/bin/sh
# The listening model in Core AI's form, for the phone's trial from iOS 27 (apps/apple/Sources/CoreAIListening.swift):
#   tools/coreai/build.sh <Phonon-2.5-English.mlpackage> <out folder>
# makes, in <out folder>:
#   Phonon-2.5-English.aimodel                 the encoder's 5, 10 and 15 s functions, op for op from the Core ML
#                                              program, the same weights as 8-bit palettes (any iPhone on 27).
#                                              Not Core ML's 6-bit palettes under a 1-bit mask: Core AI keeps
#                                              that form (303 MB) but opened it on every run, 30 s and more on an
#                                              M4, where 8-bit palettes run in 25 ms on its Neural Engine
#   Phonon-2.5-English.<arch>.aimodelc         the same compiled ahead of time for each chip Core AI compiles for
#                                              (A17 Pro and later): less of Core AI's work left for the phone
#   SIZES                                      what each weighs
# Needs macOS 27, Xcode 27 with its Metal Toolchain (xcodebuild -downloadComponent MetalToolchain), and a Python
# 3.12 with tools/coreai/requirements.txt (the venv is made here, beside the output, when PYTHON is not given).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
pkg=$1
out=$2
mkdir -p "$out"
if [ -z "${PYTHON:-}" ]; then
  [ -x "$out/.venv/bin/python" ] || { uv venv -q -p 3.12 "$out/.venv" && VIRTUAL_ENV="$out/.venv" uv pip install -q -r "$here/requirements.txt"; }
  PYTHON="$out/.venv/bin/python"
fi
name=$(basename "$pkg" .mlpackage)
rm -rf "$out/$name.aimodel"
"$PYTHON" -I "$here/export_aimodel.py" "$pkg" "$out/$name.aimodel" --functions 5,10,15
xcrun coreai-build inspect "$out/$name.aimodel" --storage
mkdir -p "$out/compiled"
xcrun coreai-build compile "$out/$name.aimodel" --platform iOS --min-deployment-version 27.0 --preferred-compute neural-engine --output "$out/compiled"
du -sh "$out/$name.aimodel" "$out"/compiled/* | tee "$out/SIZES"
