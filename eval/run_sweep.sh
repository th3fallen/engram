#!/usr/bin/env bash
# Retrieval-only reranker sweep (no answer LLM, no judge) over an already-ingested DB.
# usage: bash eval/run_sweep.sh eval/results/db/<tag>/base/engram.db <out-prefix>
set -u
cd "$(dirname "$0")/.."
DB=$1; PREFIX=${2:-sweep}
for cfg in eval/configs/sweep/*.toml; do
  n=$(basename "$cfg" .toml)
  ./target/release/engram-eval --answer none --skip-ingest --db "$DB" --config "$cfg" \
    --out "eval/results/$PREFIX-$n.json" > "eval/results/$PREFIX-$n.log" 2>&1
done
./target/release/engram-eval --answer none --skip-ingest --db "$DB" --config eval/configs/no-rerank.toml \
  --out "eval/results/$PREFIX-off.json" > "eval/results/$PREFIX-off.log" 2>&1
echo sweep-done
