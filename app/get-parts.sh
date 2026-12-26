#!/bin/zsh
# Fetches the big files that are not in this repo: the speech library the built-in voice, the model that tells your voice from others and the program for the small model, 220 MB. Each is checked, so a changed file is never used.
set -e; cd "${0:A:h}"; U=https://github.com/k2-fsa/sherpa-onnx/releases/download; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
get() { print "fetching $1"; curl -fL --progress-bar --retry 3 -o "$T/$1" "$2"; [[ "$(shasum -a 256 "$T/$1" | cut -d' ' -f1)" == "$3" ]] || { print -u2 "$1 is not the file it should be. Nothing was changed."; exit 1; }; mkdir "$T/$1.d"; tar -xf "$T/$1" -C "$T/$1.d" --strip-components 1; }
get library $U/v2.0.4/sherpa-onnx-v2.0.4-onnxruntime-1.28.0-osx-arm64-shared.tar.bz2 45bfa7348a563a86ef3e7ae6ad1f77c0f1a92ae99f0a0c899ed62befd13a8c4d
get voice $U/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2 82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427
print "fetching owner"; curl -fL --progress-bar --retry 3 -o "$T/owner.onnx" $U/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx
[[ "$(shasum -a 256 "$T/owner.onnx" | cut -d' ' -f1)" == 53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b ]] || { print -u2 "owner is not the file it should be. Nothing was changed."; exit 1; }
get understand https://github.com/ggml-org/llama.cpp/releases/download/b13710/llama-b13710-bin-macos-arm64.tar.gz b7230e12bf630c17c6a152aed77c5c9f9e2e154203013c0e54d5c1be7febb55d
mkdir -p vendor/lib vendor/voice vendor/understand
cp "$T"/library.d/lib/{libsherpa-onnx-c-api.dylib,libonnxruntime.1.dylib} vendor/lib/
cp "$T"/voice.d/{*.onnx,*.bin,tts.json,LICENSE} vendor/voice/; cp "$T/owner.onnx" vendor/voice/
for f in llama-server libllama-server-impl.dylib lib{llama-common,mtmd,llama,ggml,ggml-cpu,ggml-blas,ggml-metal,ggml-rpc,ggml-base}.1.dylib; do cp -L "$T"/understand.d/$f vendor/understand/; done
print "ready. Now: app/build.sh build-01"
