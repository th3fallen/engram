#!/usr/bin/env bash
# run11: the current core on the scenario set and on the LoCoMo subset (qwen3:30b).
cd "$(dirname "$0")/.."

while tasklist | grep -qi engram-eval; do sleep 10; done
export BIN=${BIN:?set BIN to the run11 engram-eval binary}
TAG=run11-30b bash eval/run_all.sh --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
TAG=run11-locomo bash eval/run_all.sh --data eval/benchmarks/locomo --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
echo run11-done
