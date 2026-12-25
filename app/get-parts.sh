#!/bin/zsh
# Fetches the big files that are not in this repo: the speech library and the built-in voice, 175 MB. Each is checked, so a changed file is never used.
set -e; cd "${0:A:h}"; U=https://github.com/k2-fsa/sherpa-onnx/releases/download; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
get() { print "fetching $1"; curl -fL --progress-bar --retry 3 -o "$T/$1" "$2"; [[ "$(shasum -a 256 "$T/$1" | cut -d' ' -f1)" == "$3" ]] || { print -u2 "$1 is not the file it should be. Nothing was changed."; exit 1; }; mkdir "$T/$1.d"; tar -xjf "$T/$1" -C "$T/$1.d" --strip-components 1; }
get library $U/v2.0.4/sherpa-onnx-v2.0.4-onnxruntime-1.28.0-osx-arm64-shared.tar.bz2 45bfa7348a563a86ef3e7ae6ad1f77c0f1a92ae99f0a0c899ed62befd13a8c4d
get voice $U/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2 82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427
mkdir -p vendor/lib vendor/voice
cp "$T"/library.d/lib/{libsherpa-onnx-c-api.dylib,libonnxruntime.1.dylib} vendor/lib/
cp "$T"/voice.d/{*.onnx,*.bin,tts.json,LICENSE} vendor/voice/
print "ready. Now: app/build.sh build-01"
