#!/usr/bin/env bash
# run10: after run9 (its driver log ends with "done"), the current core on the scenario set and on the LoCoMo subset (qwen3:30b).
cd "$(dirname "$0")/.."
until grep -qx "done" eval/results/run9-driver.log 2>/dev/null; do sleep 15; done
while tasklist | grep -qi engram-eval; do sleep 10; done
export BIN=${BIN:?set BIN to the run10 engram-eval binary}
TAG=run10-30b bash eval/run_all.sh --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
TAG=run10-locomo bash eval/run_all.sh --data eval/benchmarks/locomo --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b
echo run10-done
