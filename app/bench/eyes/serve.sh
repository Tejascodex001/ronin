#!/bin/zsh
# Runs a pointing model on this Mac for run.py: serve.sh <folder with model.gguf and eyes.gguf> <port> [build]
cd "${0:A:h}/../.."; H=${3:-build-21}/Ronin.app/Contents/Helpers/llama-server
exec $H -m $1/model.gguf --mmproj $1/eyes.gguf --host 127.0.0.1 --port $2 -ngl 99 -c 8192 -b 2048 -ub 2048 -np 1 --offline --no-ui --jinja ${=MORE}
