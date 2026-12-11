#!/usr/bin/env bash
# Re-judge earlier runs with the current judge prompt (numeric-range rule) so all runs share one judge.
cd "$(dirname "$0")/.."
until [ -f eval/results/run8-8b-consol-reflect.json ]; do sleep 10; done
while tasklist | grep -qi engram-eval; do sleep 5; done
for f in eval/results/run1-base-recall-llm.json eval/results/run2-base-recall-llm.json eval/results/run3-*.json eval/results/run4-30b-*.json eval/results/run5-*.json eval/results/run6-*.json eval/results/run7-30b-*.json; do
  case "$f" in *rejudged*) continue;; esac
  ./target/release/engram-eval --rejudge "$f" --judge-model qwen3:30b --out "${f%.json}.rejudged.json" > "${f%.json}.rejudged.log" 2>&1
done
echo rejudge-done
