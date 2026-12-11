"""Failure drill-down for an engram-eval results JSON.

usage: python -I eval/analyze.py eval/results/<run>.json [--all] [--id maya-02]

For each failed question prints the answer, judge reason, the auto cause, the top-k recall,
every stored memory matching any evidence keyword (with dates), and matching retain events
(including NONE = dropped as duplicate).
"""
import json
import sys
from pathlib import Path


def kw_groups(data_dir, scenario, qid):
    for p in Path(data_dir).glob("*.json"):
        s = json.loads(p.read_text(encoding="utf-8"))
        if s["id"] == scenario:
            for q in s["questions"]:
                if q["id"] == qid:
                    return [g if isinstance(g, list) else [g] for g in q["evidence_keywords"]]
    return []


def matches_any(text, groups):
    t = text.lower()
    return any(any(k.lower() in t for k in g) for g in groups)


def d(x):
    return (x or "")[:10]


def main():
    args = sys.argv[1:]
    path = args[0]
    show_all = "--all" in args
    only = args[args.index("--id") + 1] if "--id" in args else None
    run = json.loads(Path(path).read_text(encoding="utf-8"))
    data_dir = run["meta"]["args"].get("data", "eval/data")
    for s in run["scenarios"]:
        for q in s["questions"]:
            if only and q["id"] != only:
                continue
            if not show_all and q["correct"] is True and not only:
                continue
            groups = kw_groups(data_dir, s["id"], q["id"])
            print("=" * 100)
            print(f"{q['id']} [{q['category']}] correct={q['correct']} cause={q['auto_cause']} hit={q['retrieval_hit']} "
                  f"stored={q['stored_hit']} rank_rr={q['coverage_rank_rerank']} rank_norr={q['coverage_rank_norerank']}")
            print(f"Q: {q['question']}\nGOLD: {q['gold']}\nANS: {q['answer']}\nJUDGE: {q['judge_reason']}")
            if q.get("time_range"):
                print(f"time_range: {q['time_range']}")
            if q.get("reflect_queries"):
                print(f"reflect queries: {q['reflect_queries']}")
            print("-- recalled:")
            for r in q["recalled"]:
                mark = "*" if matches_any(r["text"], groups) else " "
                print(f" {mark}{r['rank']:>2} {r['score']:.3f} {r['kind'][:3]} occ={d(r.get('occurred_start'))} men={d(r['mentioned_at'])} "
                      f"{r['text'][:150]}  {r['strategies']}")
            if groups:
                print("-- stored memories matching keywords:")
                for m in s["memories"]:
                    if matches_any(m["text"], groups):
                        print(f"   {m['kind'][:3]} occ={d(m.get('occurred_start'))} men={d(m['mentioned_at'])} {m['text'][:170]}")
                print("-- retain events matching keywords:")
                for ing in s["ingest"]:
                    for e in ing["events"]:
                        if matches_any(e["text"], groups):
                            print(f"   {ing['session_id']} {e['event']:<6} {e['text'][:150]}")


if __name__ == "__main__":
    main()
