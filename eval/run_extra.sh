#!/usr/bin/env bash
# Follow-up experiments: re-judge old runs with the fixed judge, repeat run (variance), reranker ablation.
cd "$(dirname "$0")/.."
BIN=./target/release/engram-eval
while tasklist | grep -qi engram-eval; do sleep 5; done
export PATH="$HOME/.cargo/bin:$PATH"; cargo build -p engram-eval --release > eval/results/extra-build.log 2>&1 || exit 1
mkdir -p eval/results/core-snapshot-run5 && cp crates/engram-core/src/*.rs eval/results/core-snapshot-run5/
for r in run1-base-recall-llm run2-base-recall-llm; do
  $BIN --rejudge eval/results/$r.json --judge-model qwen3:30b --out eval/results/$r.rejudged.json > eval/results/$r.rejudged.log 2>&1
done
TAG=run5 bash eval/run_all.sh --judge-model qwen3:30b
$BIN --answer recall-llm --skip-ingest --config eval/configs/no-rerank.toml --judge-model qwen3:30b --db eval/results/db/run3/base/engram.db --out eval/results/run3-base-recall-llm-norerank.json > eval/results/run3-base-recall-llm-norerank.log 2>&1
$BIN --answer reflect --skip-ingest --config eval/configs/no-rerank.toml --judge-model qwen3:30b --db eval/results/db/run3/base/engram.db --out eval/results/run3-base-reflect-norerank.json > eval/results/run3-base-reflect-norerank.log 2>&1
echo extra-done
