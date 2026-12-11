#!/usr/bin/env bash
# run8: rebuild on the current core, then 30b and 8b matrices.
cd "$(dirname "$0")/.."
until [ -f eval/results/sweep6-off.json ]; do sleep 5; done
while tasklist | grep -qi engram-eval; do sleep 5; done
export PATH="$HOME/.cargo/bin:$PATH"
cargo build -p engram-eval --release > eval/results/run8-build.log 2>&1 || exit 1
mkdir -p eval/results/core-snapshot-run8 && cp crates/engram-core/src/*.rs eval/results/core-snapshot-run8/
TAG=run8-30b bash eval/run_all.sh --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
TAG=run8-8b bash eval/run_all.sh --judge-model qwen3:30b
echo run8-done
