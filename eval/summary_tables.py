"""Print the markdown tables for eval/results/SUMMARY.md (all runs + reranker sweep).

usage: python -I eval/summary_tables.py   (run from the repo root)
"""
import glob
import json
import os

R = "eval/results"
CATS = ["single_hop", "multi_hop", "temporal", "knowledge_update", "preference", "assistant_experience", "abstention"]
SHORT = ["single", "multi", "temporal", "KU", "pref", "asst_exp", "abst"]

# run id -> (core notes, judge)
CORE = {
    "run1": ("A", "rejudged"),
    "run2": ("B", "rejudged"),
    "run3": ("C", "rejudged"),
    "run4-30b": ("C", "rejudged"),
    "run5": ("C (repeat of run3)", "rejudged"),
    "run6": ("D", "rejudged"),
    "run7-30b": ("D", "rejudged"),
    "run8-30b": ("E", "live"),
    "run8-8b": ("E", "live"),
}


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def pct(a):
    return f"{a['accuracy'] * 100:.1f}" if a else "-"


def log_extraction(tag):
    """Older runs: count extraction calls / truncated replies from the ingest run's LLM log."""
    p = f"{R}/{tag}-base-recall-llm.llm.jsonl"
    if not os.path.exists(p):
        return "-"
    n = t = 0
    with open(p, encoding="utf-8") as f:
        for line in f:
            d = json.loads(line)
            if d["task"] == "TASK: extract_facts":
                n += 1
                t += (d.get("output_tokens") or 0) >= (d.get("max_tokens") or 4096)
    return f"{n}/{t}/0 (log)"


def runs_table():
    rows = []
    files = []
    for tag in CORE:
        for step in ["base-recall-llm", "base-reflect", "consol-recall-llm", "consol-reflect"]:
            p = f"{R}/{tag}-{step}.json"
            rj = f"{R}/{tag}-{step}.rejudged.json"
            if os.path.exists(rj):
                files.append((tag, step, rj))
            if os.path.exists(p) and not os.path.exists(rj):
                files.append((tag, step, p))
    for extra, label in [("run3-base-recall-llm-norerank", "base-recall-llm, rerank off"), ("run3-base-reflect-norerank", "base-reflect, rerank off")]:
        p = f"{R}/{extra}.json"
        if os.path.exists(p):
            files.append(("run3", label, p))
    print("| run | core | llm | answer / consolidation | judged | overall | " + " | ".join(SHORT) + " | hit@10 | stored | extraction calls/trunc/retry | 0-fact sessions |")
    print("|---" * (11 + len(SHORT)) + "|")
    for tag, step, p in files:
        r = load(p)
        s = r["summary"]
        llm = r["meta"]["llm"].split("/")[-1]
        e = s.get("extraction")
        ex = f"{e['calls']}/{e['truncated']}/{e['retried']}" if e else log_extraction(tag)
        zero = sum(1 for sc in r["scenarios"] for i in sc["ingest"] if not i["events"])
        print(
            f"| {tag} | {CORE[tag][0]} | {llm} | {step} | {CORE[tag][1]} | **{pct(s['overall'])}** | "
            + " | ".join(pct(s["by_category"].get(c)) for c in CATS)
            + f" | {s['retrieval_hit_rate'] * 100:.1f} | {s['stored_hit_rate'] * 100:.1f} | {ex} | {zero} |"
        )


def latency_table():
    print("| run / config | llm | retain mean/p95 ms | recall mean/p95 ms | answer mean/p95 ms | consolidation ms | memories / entities / links / observations |")
    print("|---|---|---|---|---|---|---|")
    for tag in ["run8-8b", "run8-30b"]:
        for step in ["base-recall-llm", "base-reflect", "consol-recall-llm", "consol-reflect"]:
            p = f"{R}/{tag}-{step}.json"
            if not os.path.exists(p):
                continue
            s = load(p)["summary"]
            llm = load(p)["meta"]["llm"].split("/")[-1]
            print(
                f"| {tag} {step} | {llm} | {s['retain_latency']['mean_ms']:.0f} / {s['retain_latency']['p95_ms']} | "
                f"{s['recall_latency']['mean_ms']:.0f} / {s['recall_latency']['p95_ms']} | {s['answer_latency']['mean_ms']:.0f} / {s['answer_latency']['p95_ms']} | "
                f"{s['consolidation_ms'] or '-'} | {s['total_memories']} / {s['entities']} / {s['links']} / {s['observations']} |"
            )


def sweep_table(prefix="sweep6"):
    files = sorted(glob.glob(f"{R}/{prefix}-*.json"))
    if not files:
        return
    print("| reranker | weight | hit@3 | hit@5 | hit@10 | hit@20 | MRR | recall mean / p95 ms |")
    print("|---|---|---|---|---|---|---|---|")
    off = None
    for p in files:
        r = load(p)
        s = r["summary"]
        name = os.path.basename(p)[len(prefix) + 1 : -5]
        if name == "off":
            off = s
            continue
        model, w = name.rsplit("-w", 1)
        k = s["ranking_rerank"]
        print(
            f"| {r['meta']['reranker']} | {w} | {k['hit_at_3'] * 100:.1f} | {k['hit_at_5'] * 100:.1f} | {k['hit_at_10'] * 100:.1f} | "
            f"{k['hit_at_20'] * 100:.1f} | {k['mrr']:.3f} | {s['recall_latency']['mean_ms']:.0f} / {s['recall_latency']['p95_ms']} |"
        )
    if off:
        k = off["ranking_norerank"]
        print(
            f"| off (fusion order) | - | {k['hit_at_3'] * 100:.1f} | {k['hit_at_5'] * 100:.1f} | {k['hit_at_10'] * 100:.1f} | "
            f"{k['hit_at_20'] * 100:.1f} | {k['mrr']:.3f} | {off['recall_latency']['mean_ms']:.0f} / {off['recall_latency']['p95_ms']} |"
        )


if __name__ == "__main__":
    import sys
    which = sys.argv[1] if len(sys.argv) > 1 else "all"
    if which in ("all", "runs"):
        runs_table()
        print()
    if which in ("all", "latency"):
        latency_table()
        print()
    if which in ("all", "sweep"):
        sweep_table()
