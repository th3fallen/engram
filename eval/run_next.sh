#!/usr/bin/env bash
# After the previous batch: rebuild on the current core, full 8b + 30b matrices, then the reranker sweep.
cd "$(dirname "$0")/.."
until [ -f eval/results/run3-base-reflect-norerank.json ]; do sleep 5; done
while tasklist | grep -qi engram-eval; do sleep 5; done
export PATH="$HOME/.cargo/bin:$PATH"
cargo build -p engram-eval --release > eval/results/run6-build.log 2>&1 || exit 1
mkdir -p eval/results/core-snapshot-run6 && cp crates/engram-core/src/*.rs eval/results/core-snapshot-run6/
TAG=run6 bash eval/run_all.sh --judge-model qwen3:30b
TAG=run7-30b bash eval/run_all.sh --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
bash eval/run_sweep.sh eval/results/db/run6/base/engram.db sweep6
echo next-done
