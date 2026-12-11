#!/usr/bin/env bash
# Full eval matrix: ingest once, answer with recall-llm and reflect, then consolidate a copy and repeat.
set -u
cd "$(dirname "$0")/.."
BIN=${BIN:-./target/release/engram-eval}
TAG=${TAG:-$(date -u +%Y%m%dT%H%M%SZ)}
DB=eval/results/db/$TAG
mkdir -p "$DB/base" "$DB/consol"
$BIN --answer recall-llm --db "$DB/base/engram.db" --out "eval/results/$TAG-base-recall-llm.json" --llm-log "eval/results/$TAG-base-recall-llm.llm.jsonl" "$@" > "eval/results/$TAG-base-recall-llm.log" 2>&1
$BIN --answer reflect --skip-ingest --db "$DB/base/engram.db" --out "eval/results/$TAG-base-reflect.json" --llm-log "eval/results/$TAG-base-reflect.llm.jsonl" "$@" > "eval/results/$TAG-base-reflect.log" 2>&1
cp "$DB/base/engram.db"* "$DB/consol/"
$BIN --answer recall-llm --skip-ingest --consolidate --db "$DB/consol/engram.db" --out "eval/results/$TAG-consol-recall-llm.json" --llm-log "eval/results/$TAG-consol-recall-llm.llm.jsonl" "$@" > "eval/results/$TAG-consol-recall-llm.log" 2>&1
$BIN --answer reflect --skip-ingest --db "$DB/consol/engram.db" --out "eval/results/$TAG-consol-reflect.json" --llm-log "eval/results/$TAG-consol-reflect.llm.jsonl" "$@" > "eval/results/$TAG-consol-reflect.log" 2>&1
echo done
