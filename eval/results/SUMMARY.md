# engram-eval summary

Harness: `crates/engram-eval` (binary `engram-eval`). Data: `eval/data/*.json`, 4 synthetic users with 8 sessions each, 79 questions
(10 single_hop, 9 multi_hop, 15 temporal, 18 knowledge_update, 7 preference, 12 assistant_experience, 8 abstention).
Stack: Ollama qwen3:8b or qwen3:30b with thinking off, local `BAAI/bge-small-en-v1.5` embeddings, local
`jinaai/jina-reranker-v1-turbo-en` reranker at weight 0.8 (the old default), recall top-k 10.

**Judge:** every number below comes from the same judge: qwen3:30b with a LoCoMo/LongMemEval-style prompt plus a numeric-range
rule. run1-run7 were re-judged with it (`*.rejudged.json`); run8 was judged live. Older runs were first judged by a stricter 8b
judge (run1/run2 scored 63.3% there). The judge still makes about 1-2 errors per run. For example, in run8-30b base-reflect it
marked "approximately 4 months" wrong against a gold of "roughly 4-5 months".

**Noise:** run3 and run5 ran on an identical core but scored differently: 74.7 vs 79.7, 86.1 vs 87.3, 81.0 vs 87.3 and 88.6 vs 89.9.
Treat a difference of 3 questions or less (about 4 points) as noise.

Reproduce: `TAG=<tag> bash eval/run_all.sh --judge-model qwen3:30b [--config eval/configs/qwen3-30b.toml]` (ingest, then recall-llm,
reflect, then consolidate a copy and run recall-llm and reflect again). Retrieval-only sweep:
`bash eval/run_sweep.sh <db> <prefix>`. Tables: `python -I eval/summary_tables.py`. Failure drill-down:
`python -I eval/analyze.py eval/results/<run>.json [--id maya-02]`. Re-judge: `engram-eval --rejudge <results.json> --judge-model qwen3:30b`.

## Core versions (snapshots in `eval/results/core-snapshot-run*/`)

- **A** run1: original core. **B** run2: date lookup table, clean_facts, entity merge, recall dedup.
  Re-judged scores: run1 69.6, run2 77.2 (base recall-llm). run1 lost 5 sessions to extraction and run2 lost 4.
- **C** run3, run4-30b, run5: "preserve every detail" rule and a few-shot example. run5 repeats run3 to measure variance.
- **D** run6, run7-30b: truncated-JSON salvage/retry, reflect CURRENT STATE and NO GUESSING rules, consolidation off-topic guard.
  The retry never fired: `extract_json` on a truncated reply returned the nested `"causes": []` array, which counted as a complete
  empty list. As a result run7-30b lost 3/32 sessions (h6, s7, p6). The fixture is in
  `crates/engram-eval/tests/fixtures/truncated_30b_reply.txt` and the test is `tests/truncated_reply.rs`.
- **E** run8-30b, run8-8b: the retry hole is fixed. The few-shot example is replaced with one unrelated to the eval data. The
  old example was derived from eval/data (Maya adopting Biscuit): it leaked test content and taught the model to write "The user".
  New rules: name the speaker, say what named things are, and store passing preferences as facts. The eval-derived examples were
  removed from NO GUESSING. **run8 can't be compared directly with run3-run7**, partly because the leak is gone: earlier numbers,
  especially on maya questions, may be inflated or deflated by the leaked example.

## Runs 3-8 (accuracy %, same 30b judge)

| run | core | llm | answer / consolidation | judged | overall | single | multi | temporal | KU | pref | asst_exp | abst | hit@10 | stored | extraction calls/trunc/retry | 0-fact sessions |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| run3 | C | qwen3:8b | base-recall-llm | rejudged | **74.7** | 90.0 | 77.8 | 86.7 | 72.2 | 85.7 | 41.7 | 75.0 | 85.9 | 94.4 | 32/0/0 (log) | 0 |
| run3 | C | qwen3:8b | base-reflect | rejudged | **86.1** | 90.0 | 100.0 | 80.0 | 88.9 | 100.0 | 66.7 | 87.5 | 85.9 | 94.4 | 32/0/0 (log) | 0 |
| run3 | C | qwen3:8b | consol-recall-llm | rejudged | **81.0** | 90.0 | 100.0 | 73.3 | 88.9 | 85.7 | 58.3 | 75.0 | 90.1 | 94.4 | 32/0/0 (log) | 0 |
| run3 | C | qwen3:8b | consol-reflect | rejudged | **88.6** | 90.0 | 88.9 | 86.7 | 94.4 | 100.0 | 66.7 | 100.0 | 90.1 | 94.4 | 32/0/0 (log) | 0 |
| run4-30b | C | qwen3:30b | base-recall-llm | rejudged | **78.5** | 90.0 | 77.8 | 66.7 | 72.2 | 85.7 | 75.0 | 100.0 | 87.3 | 95.8 | 32/2/0 (log) | 2 |
| run4-30b | C | qwen3:30b | base-reflect | rejudged | **84.8** | 100.0 | 88.9 | 86.7 | 72.2 | 85.7 | 100.0 | 62.5 | 88.7 | 95.8 | 32/2/0 (log) | 2 |
| run4-30b | C | qwen3:30b | consol-recall-llm | rejudged | **77.2** | 90.0 | 77.8 | 73.3 | 72.2 | 71.4 | 66.7 | 100.0 | 85.9 | 95.8 | 32/2/0 (log) | 2 |
| run4-30b | C | qwen3:30b | consol-reflect | rejudged | **84.8** | 90.0 | 100.0 | 86.7 | 77.8 | 85.7 | 91.7 | 62.5 | 85.9 | 95.8 | 32/2/0 (log) | 2 |
| run5 | C (repeat of run3) | qwen3:8b | base-recall-llm | rejudged | **79.7** | 80.0 | 77.8 | 73.3 | 77.8 | 71.4 | 91.7 | 87.5 | 84.5 | 97.2 | 32/0/0 (log) | 0 |
| run5 | C (repeat of run3) | qwen3:8b | base-reflect | rejudged | **87.3** | 90.0 | 88.9 | 86.7 | 88.9 | 71.4 | 91.7 | 87.5 | 84.5 | 97.2 | 32/0/0 (log) | 0 |
| run5 | C (repeat of run3) | qwen3:8b | consol-recall-llm | rejudged | **87.3** | 90.0 | 88.9 | 93.3 | 88.9 | 71.4 | 91.7 | 75.0 | 90.1 | 97.2 | 32/0/0 (log) | 0 |
| run5 | C (repeat of run3) | qwen3:8b | consol-reflect | rejudged | **89.9** | 90.0 | 100.0 | 80.0 | 94.4 | 71.4 | 91.7 | 100.0 | 90.1 | 97.2 | 32/0/0 (log) | 0 |
| run6 | D | qwen3:8b | base-recall-llm | rejudged | **84.8** | 70.0 | 100.0 | 66.7 | 88.9 | 85.7 | 100.0 | 87.5 | 87.3 | 98.6 | 32/0/0 | 0 |
| run6 | D | qwen3:8b | base-reflect | rejudged | **87.3** | 80.0 | 100.0 | 86.7 | 88.9 | 71.4 | 91.7 | 87.5 | 88.7 | 98.6 | 32/0/0 | 0 |
| run6 | D | qwen3:8b | consol-recall-llm | rejudged | **84.8** | 80.0 | 100.0 | 73.3 | 88.9 | 71.4 | 100.0 | 75.0 | 91.5 | 98.6 | 32/0/0 | 0 |
| run6 | D | qwen3:8b | consol-reflect | rejudged | **87.3** | 80.0 | 100.0 | 73.3 | 94.4 | 71.4 | 100.0 | 87.5 | 91.5 | 98.6 | 32/0/0 | 0 |
| run7-30b | D | qwen3:30b | base-recall-llm | rejudged | **83.5** | 80.0 | 77.8 | 66.7 | 94.4 | 71.4 | 91.7 | 100.0 | 87.3 | 93.0 | 32/3/0 | 3 |
| run7-30b | D | qwen3:30b | base-reflect | rejudged | **83.5** | 80.0 | 77.8 | 73.3 | 88.9 | 85.7 | 100.0 | 75.0 | 85.9 | 93.0 | 32/3/0 | 3 |
| run7-30b | D | qwen3:30b | consol-recall-llm | rejudged | **82.3** | 90.0 | 88.9 | 66.7 | 83.3 | 71.4 | 83.3 | 100.0 | 90.1 | 93.0 | 32/3/0 | 3 |
| run7-30b | D | qwen3:30b | consol-reflect | rejudged | **82.3** | 90.0 | 88.9 | 66.7 | 83.3 | 71.4 | 91.7 | 87.5 | 90.1 | 93.0 | 32/3/0 | 3 |
| run8-30b | E | qwen3:30b | base-recall-llm | live | **89.9** | 100.0 | 77.8 | 80.0 | 100.0 | 85.7 | 83.3 | 100.0 | 95.8 | 100.0 | 32/0/0 | 0 |
| run8-30b | E | qwen3:30b | base-reflect | live | **92.4** | 100.0 | 88.9 | 86.7 | 94.4 | 100.0 | 100.0 | 75.0 | 95.8 | 100.0 | 32/0/0 | 0 |
| run8-30b | E | qwen3:30b | consol-recall-llm | live | **92.4** | 100.0 | 88.9 | 93.3 | 94.4 | 85.7 | 83.3 | 100.0 | 98.6 | 100.0 | 32/0/0 | 0 |
| run8-30b | E | qwen3:30b | consol-reflect | live | **93.7** | 100.0 | 88.9 | 100.0 | 94.4 | 100.0 | 100.0 | 62.5 | 98.6 | 100.0 | 32/0/0 | 0 |
| run8-8b | E | qwen3:8b | base-recall-llm | live | **75.9** | 80.0 | 66.7 | 80.0 | 72.2 | 100.0 | 66.7 | 75.0 | 87.3 | 98.6 | 32/0/0 | 0 |
| run8-8b | E | qwen3:8b | base-reflect | live | **83.5** | 90.0 | 77.8 | 86.7 | 77.8 | 100.0 | 83.3 | 75.0 | 87.3 | 98.6 | 32/0/0 | 0 |
| run8-8b | E | qwen3:8b | consol-recall-llm | live | **82.3** | 80.0 | 88.9 | 80.0 | 77.8 | 100.0 | 83.3 | 75.0 | 93.0 | 98.6 | 32/0/0 | 0 |
| run8-8b | E | qwen3:8b | consol-reflect | live | **88.6** | 90.0 | 100.0 | 93.3 | 77.8 | 100.0 | 83.3 | 87.5 | 93.0 | 98.6 | 32/0/0 | 0 |
| run3 | C | qwen3:8b | base-recall-llm, rerank off | rejudged | **72.2** | 90.0 | 66.7 | 86.7 | 66.7 | 85.7 | 33.3 | 87.5 | 87.3 | 94.4 | 32/0/0 (log) | 0 |
| run3 | C | qwen3:8b | base-reflect, rerank off | rejudged | **86.1** | 90.0 | 100.0 | 86.7 | 83.3 | 100.0 | 75.0 | 75.0 | 87.3 | 94.4 | 32/0/0 (log) | 0 |


Abbreviations: KU = knowledge_update, asst_exp = assistant_experience, abst = abstention. hit@10: the top-10 recall covers every
evidence keyword group (71 answerable questions). stored: some stored memories cover them. extraction calls/trunc/retry: extraction
LLM calls / replies that hit max_tokens 4096 / retries at raised temperature ("(log)" means counted from the LLM log). **0-fact
sessions** = sessions that produced no memory at all (the empty-sessions column). The "rerank off" rows use the run3 DB with the
reranker disabled.

### Latency and store size (current core E)

| run / config | llm | retain mean/p95 ms | recall mean/p95 ms | answer mean/p95 ms | consolidation ms | memories / entities / links / observations |
|---|---|---|---|---|---|---|
| run8-8b base-recall-llm | qwen3:8b | 3357 / 5035 | 131 / 157 | 177 / 280 | - | 234 / 95 / 366 / 0 |
| run8-8b base-reflect | qwen3:8b | 3357 / 5035 | 132 / 158 | 496 / 766 | - | 234 / 95 / 366 / 0 |
| run8-8b consol-recall-llm | qwen3:8b | 3357 / 5035 | 513 / 756 | 214 / 339 | 116977 | 256 / 95 / 534 / 22 |
| run8-8b consol-reflect | qwen3:8b | 3357 / 5035 | 530 / 1002 | 974 / 1445 | - | 256 / 95 / 534 / 22 |
| run8-30b base-recall-llm | qwen3:30b | 2704 / 3738 | 120 / 145 | 2839 / 9763 | - | 210 / 92 / 321 / 0 |
| run8-30b base-reflect | qwen3:30b | 2704 / 3738 | 122 / 140 | 465 / 673 | - | 210 / 92 / 321 / 0 |
| run8-30b consol-recall-llm | qwen3:30b | 2704 / 3738 | 250 / 454 | 2791 / 7542 | 54183 | 236 / 92 / 429 / 26 |
| run8-30b consol-reflect | qwen3:30b | 2704 / 3738 | 254 / 463 | 656 / 949 | - | 236 / 92 / 429 / 26 |


## Reranker sweep (retrieval only, `--answer none`, run6 base DB, 71 answerable questions)

Coverage rank = the smallest k at which the top-k recalled memories together contain every evidence keyword group (top-50
recall). "recall ms" is the timed top-10 recall on CPU (embedding, 4 strategies, fusion and rerank). Its difference from "off" is
the rerank cost. The first bge-base row's mean includes loading the model. One question = 1.4 points.

| reranker | weight | hit@3 | hit@5 | hit@10 | hit@20 | MRR | recall mean / p95 ms |
|---|---|---|---|---|---|---|---|
| local/bge-reranker-base | 0.3 | 85.9 | 87.3 | 90.1 | 90.1 | 0.757 | 496 / 452 |
| local/bge-reranker-base | 0.5 | 84.5 | 87.3 | 90.1 | 90.1 | 0.720 | 404 / 467 |
| local/bge-reranker-base | 0.8 | 81.7 | 88.7 | 91.5 | 91.5 | 0.715 | 410 / 479 |
| local/bge-reranker-base | 1.0 | 77.5 | 87.3 | 94.4 | 97.2 | 0.731 | 418 / 498 |
| local/bge-reranker-v2-m3 | 0.3 | 85.9 | 87.3 | 90.1 | 90.1 | 0.763 | 1337 / 1529 |
| local/bge-reranker-v2-m3 | 0.5 | 85.9 | 87.3 | 90.1 | 90.1 | 0.771 | 1035 / 1264 |
| local/bge-reranker-v2-m3 | 0.8 | 84.5 | 88.7 | 91.5 | 93.0 | 0.760 | 1039 / 1306 |
| local/bge-reranker-v2-m3 | 1.0 | 85.9 | 93.0 | 94.4 | 95.8 | 0.776 | 1041 / 1254 |
| local/jina-reranker-v1-turbo-en | 0.3 | 80.3 | 87.3 | 90.1 | 90.1 | 0.697 | 123 / 135 |
| local/jina-reranker-v1-turbo-en | 0.5 | 76.1 | 84.5 | 90.1 | 90.1 | 0.686 | 123 / 135 |
| local/jina-reranker-v1-turbo-en | 0.8 | 74.6 | 84.5 | 88.7 | 91.5 | 0.670 | 123 / 134 |
| local/jina-reranker-v1-turbo-en | 1.0 | 71.8 | 80.3 | 87.3 | 93.0 | 0.641 | 123 / 139 |
| off (fusion order) | - | 76.1 | 85.9 | 90.1 | 90.1 | 0.617 | 8 / 7 |

- jina-reranker-v1-turbo at 0.8 (the old default) **ranks worse than no reranker** at hit@3/5/10. Its MRR gain (.617 to .670) comes
  from moving already-found items up. It also demotes evidence that doesn't repeat the question's words. Examples:
  maya-08 rank 2 to 14, maya-10 4 to 10, hal-16 3 to 8, daniel-11 1 to 5. In run8-8b, hit@10 was 87% reranked vs 94% without.
- bge-reranker-base at 0.3: hit@3 86 (+10 over off), MRR .757, about 410 ms per recall on CPU (3.3x jina).
  bge-reranker-v2-m3 is marginally better (MRR .771-.776) but takes about 1.0-1.3 s per recall and is a 2.2 GB download.
  Its ONNX comes from the third-party HF repo `rozgo/bge-reranker-v2-m3`.
- **Recommended (already applied as core defaults by the lead): bge-reranker-base, rerank_weight 0.3, rerank_top_n 30.**
  The rerank_top_n 30 setting was not part of this sweep. If recall latency must stay near 120 ms, keep jina at weight 0.3.

## Recommendation

- **Default: qwen3:30b + reflect + consolidation.** run8-30b consol-reflect scored 93.7%. 30b beats 8b in every run8 config
  (89.9/92.4/92.4/93.7 vs 75.9/83.5/82.3/88.6), stores 100% of the evidence, and had 0 truncations on core E. It needs about
  19 GB of VRAM. With 8b, use reflect + consolidation (88.6%).
- **reflect >= recall-llm** in all 14 paired configs: 12 wins (+1.3 to +11.4 points) and 2 ties (run7). It costs about 0.5-1 s per answer.
  30b recall-llm answers take 2.8 s mean and up to about 10 s at p95, because qwen3:30b spends 1.5-4k hidden tokens on the
  plain-text answer prompt even with `think:false`. The schema-constrained calls (reflect, extraction) don't have this problem.
- **Consolidation** helps reflect more often than not (run8: +1.3 on 30b, +5.1 on 8b; run3/run5 +2.5; run4 and run6 0; run7 -1.2).
  The costs: recall p95 is 2-4x slower (450-1000 ms) because of observations and links, and 30b abstention gets worse (62.5%)
  because large observations feed hallucinations (see 3 below).

## Remaining failures on core E (causes checked by hand with `eval/analyze.py`)

1. **The LLM resolves relative dates wrongly.** daniel-08/11: "We opened Round Rock on Saturday!!" in a session dated Tue
   2026-10-06 was stored as 10-01, 10-02 or 10-05 across runs, and never as Oct 3. This happened with both models in every run.
   priya-10: "Ines moved in ... in September" got occurred = session date (10-02), so the before/after answer is wrong.
   Suggested fix: resolve relative expressions in code (the engram_text weekday/month logic), not in the LLM. The new inline
   annotation targets this but is untested (see Next).
2. **Recency is keyed on the event date.** maya-07 (run8-8b): "Maya signed up for the Seattle Marathon on 2026-11-29" used the
   race date as the sign-up date. Under CURRENT STATE it then outranked the 11-02 withdrawal, and the answer was "she will run
   it". Suggested fix: order state changes by mentioned_at, and drop an occurred date later than mentioned_at for past-tense facts.
3. **Hallucination by reusing names on abstention questions.** maya-18 "Maya's cat" was answered "Biscuit" (her dog) by 8b and
   30b in every run. maya-19: "University of Oregon", taken from "Oregon Humane Society". hal-19: "son" was answered "Owen" (a
   grandson). The NO GUESSING rule didn't stop these. In the consolidated runs the source was a ~1000-character kitchen-sink
   observation. Suggested fix: grounding check, where the asked-for type (cat, son, university, conference) must appear in a
   cited memory, otherwise answer "not mentioned". The new reflect `grounding` field may cover this (untested).
4. **Reflect never searches again.** It made 0 follow-up queries across 79 questions × all runs × both models. Multi-hop
   questions whose second hop isn't in the first pool fail: daniel-12 (Sofia's previous job, rank 35) and maya-12 (rank 12-24).
   Suggested fix: force one decomposition round, or run per-entity sub-queries.
5. **Consolidation builds kitchen-sink observations.** Examples: 31 proofs and ~1000 characters in one daniel observation, and
   one maya observation that mixes the dog, the sister's wedding and pet insurance. They also mix stale and current state
   ("considering Ballard or Fremont" next to "moved into Ballard"). Suggested fix: one topic per observation (all proofs must
   share an entity), a length/proof cap with re-splitting, and dropping superseded statements on update.
6. **Counting updates (hal-05).** The facts about Hazel's birth never say "grandchild", so "how many grandchildren" retrieves
   "grandkids Owen and Mia" (Hazel at rank 25+). Suggested fix: state the relationship to the user in extracted facts.
7. **8b still drops details.** maya-03 lost the $1,800 vet cost (8b in run6 and run8; 30b keeps it). daniel-18 attributed the
   assistant's East Austin lean to the wrong subject.
8. **Truncation:** 0/32 in run8. Fixed (it was 2-4/32 per run before, and each truncation lost a whole session).

## Next

- engram-core now also has inline relative-date annotation for extraction, a reflect `grounding` field, and serde_json
  `preserve_order` (schemas keep the authored key order). **None of these is covered by the eval yet: a run9 on qwen3:30b is
  needed** (`TAG=run9-30b bash eval/run_all.sh --config eval/configs/qwen3-30b.toml --judge-model qwen3:30b`). It should check
  failures 1, 3 and the truncation count.
- Re-run the reranker sweep on the run9 DB with rerank_top_n 30 to confirm the new defaults. Repeat each config twice: run-to-run
  noise is about ±3 questions.
