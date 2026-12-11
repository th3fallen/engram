"""Side-by-side table of several engram-eval results files.

usage: python -I eval/compare.py label1=eval/results/a.json label2=eval/results/b.json ...
"""
import json
import sys

CATS = ["single_hop", "multi_hop", "temporal", "knowledge_update", "preference", "assistant_experience", "abstention"]


def pct(a):
    return f"{a['accuracy'] * 100:.1f}% ({a['correct']}/{a['n']})" if a else "-"


def main():
    runs = []
    for arg in sys.argv[1:]:
        label, path = arg.split("=", 1)
        runs.append((label, json.load(open(path, encoding="utf-8"))))
    head = "| metric | " + " | ".join(l for l, _ in runs) + " |"
    print(head)
    print("|---" * (len(runs) + 1) + "|")

    def row(name, f):
        print(f"| {name} | " + " | ".join(f(r) for _, r in runs) + " |")

    row("**overall**", lambda r: "**" + pct(r["summary"]["overall"]) + "**")
    for c in CATS:
        row(c, lambda r, c=c: pct(r["summary"]["by_category"].get(c)))
    row("retrieval hit@10", lambda r: f"{r['summary']['retrieval_hit_rate'] * 100:.1f}%")
    row("evidence stored", lambda r: f"{r['summary']['stored_hit_rate'] * 100:.1f}%")
    row("retain mean/p95 ms", lambda r: f"{r['summary']['retain_latency']['mean_ms']:.0f}/{r['summary']['retain_latency']['p95_ms']}")
    row("recall mean/p95 ms", lambda r: f"{r['summary']['recall_latency']['mean_ms']:.0f}/{r['summary']['recall_latency']['p95_ms']}")
    row("answer mean/p95 ms", lambda r: f"{r['summary']['answer_latency']['mean_ms']:.0f}/{r['summary']['answer_latency']['p95_ms']}")
    row("mem/ent/links/obs", lambda r: f"{r['summary']['total_memories']}/{r['summary']['entities']}/{r['summary']['links']}/{r['summary']['observations']}")
    def rk(r, key):
        x = r["summary"].get(key)
        return f"{x['hit_at_3']*100:.0f}/{x['hit_at_5']*100:.0f}/{x['hit_at_10']*100:.0f}/{x['hit_at_20']*100:.0f}% mrr {x['mrr']:.3f}" if x else "-"
    row("top-50 rerank hit@3/5/10/20, MRR", lambda r: rk(r, "ranking_rerank"))
    row("top-50 no-rerank hit@3/5/10/20, MRR", lambda r: rk(r, "ranking_norerank"))
    row("extraction calls/truncated/retried", lambda r: (lambda e: f"{e['calls']}/{e['truncated']}/{e['retried']}" if e else "-")(r["summary"].get("extraction")))
    row("sessions with 0 facts", lambda r: str(sum(1 for s in r["scenarios"] for i in s["ingest"] if not i["events"])) if any(s["ingest"] for s in r["scenarios"]) else "-")


if __name__ == "__main__":
    main()
