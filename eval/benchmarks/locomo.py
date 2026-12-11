"""Convert a LoCoMo subset into engram-eval scenarios.

LoCoMo (Maharana et al., 2024; https://github.com/snap-research/locomo) is the long-conversation
memory benchmark mem0 and Hindsight report on. Its data is CC BY-NC 4.0, so it is downloaded on
demand into eval/benchmarks/.cache and the converted files go to eval/benchmarks/locomo/ (both
gitignored); nothing from it is committed.

    python eval/benchmarks/locomo.py                       # 2 conversations, 40 questions each
    python eval/benchmarks/locomo.py --conversations conv-26,conv-44 --per-conversation 0   # all questions
    target/release/engram-eval --data eval/benchmarks/locomo --answer reflect ...

Categories: 1 multi-hop, 2 temporal, 3 open-domain, 4 single-hop. Category 5 (adversarial:
questions about things said by the other speaker) is left out, as in the mem0 and Hindsight papers.
Questions are sampled per category in proportion, with a fixed seed, so runs are comparable.

evidence_keywords (used only for the retrieval hit@k metric) are content words of the gold
answer, so hit@k is approximate here; judged accuracy is the number to compare.
"""

import argparse
import json
import random
import re
import sys
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

URL = "https://raw.githubusercontent.com/snap-research/locomo/main/data/locomo10.json"
HERE = Path(__file__).resolve().parent
CATEGORY = {1: "multi_hop", 2: "temporal", 3: "open_domain", 4: "single_hop"}
STOP = set(
    """a an the and or but of to in on at for with by from as is are was were be been being it its this that these those
    he she they them his her their him i you we us our my your me not no yes so than then there here into over about after
    before during since until also just very more most some any all each other such only own same can could would should will
    may might must do does did done have has had having because while when where which who whom what why how likely""".split()
)


def fetch(cache: Path) -> list:
    path = cache / "locomo10.json"
    if not path.exists():
        cache.mkdir(parents=True, exist_ok=True)
        print(f"downloading {URL}", file=sys.stderr)
        with urllib.request.urlopen(URL, timeout=60) as r:
            path.write_bytes(r.read())
    return json.loads(path.read_text(encoding="utf-8"))


def parse_date(s: str) -> datetime:
    # "1:56 pm on 8 May, 2023"
    return datetime.strptime(s.strip(), "%I:%M %p on %d %B, %Y").replace(tzinfo=timezone.utc)


def keywords(answer: str) -> list:
    words = []
    for w in re.findall(r"[A-Za-z0-9][A-Za-z0-9'\-]*", answer):
        lw = w.lower().strip("'-")
        if len(lw) >= 3 and lw not in STOP and lw not in words:
            words.append(lw)
    # The longest words are the most specific; keep up to three groups.
    words.sort(key=len, reverse=True)
    return words[:3] or [answer.strip().lower()]


def sample(qa: list, n: int, rng: random.Random) -> list:
    qs = [q for q in qa if q.get("category") in CATEGORY and "answer" in q]
    if n <= 0 or n >= len(qs):
        return qs
    by_cat: dict = {}
    for q in qs:
        by_cat.setdefault(q["category"], []).append(q)
    # Proportional allocation, at least one per category, largest remainders first.
    quota = {c: max(1, int(n * len(v) / len(qs))) for c, v in by_cat.items()}
    while sum(quota.values()) > n:
        quota[max(quota, key=quota.get)] -= 1
    rest = sorted(by_cat, key=lambda c: len(by_cat[c]) - quota[c], reverse=True)
    i = 0
    while sum(quota.values()) < n:
        c = rest[i % len(rest)]
        if quota[c] < len(by_cat[c]):
            quota[c] += 1
        i += 1
    picked = []
    for c, v in by_cat.items():
        picked += rng.sample(v, quota[c])
    # Keep the dataset's order so files read naturally.
    order = {id(q): i for i, q in enumerate(qa)}
    return sorted(picked, key=lambda q: order[id(q)])


def convert(sample_: dict, per_conv: int, seed: int) -> dict:
    conv = sample_["conversation"]
    a, b = conv["speaker_a"], conv["speaker_b"]
    sessions = []
    n = 1
    while f"session_{n}" in conv:
        turns = []
        for t in conv[f"session_{n}"]:
            text = t["text"].strip()
            if t.get("blip_caption"):
                text = f"{text} [shares a photo: {t['blip_caption'].strip()}]".strip()
            turns.append({"role": "user", "name": t["speaker"], "content": text})
        sessions.append({"id": f"s{n}", "timestamp": parse_date(conv[f"session_{n}_date_time"]).isoformat().replace("+00:00", "Z"), "turns": turns})
        n += 1
    rng = random.Random(f"{seed}-{sample_['sample_id']}")
    questions = []
    for i, q in enumerate(sample(sample_["qa"], per_conv, rng)):
        answer = str(q["answer"])
        ev_sessions = sorted({f"s{m.group(1)}" for e in q.get("evidence", []) for m in [re.match(r"D(\d+):", str(e))] if m and f"session_{m.group(1)}" in conv}, key=lambda s: int(s[1:]))
        questions.append(
            {
                "id": f"{sample_['sample_id']}-{i + 1:03d}",
                "category": CATEGORY[q["category"]],
                "question": q["question"],
                "answer": answer,
                "evidence_keywords": keywords(answer),
                "evidence_sessions": ev_sessions,
            }
        )
    return {
        "id": sample_["sample_id"],
        "description": f"LoCoMo {sample_['sample_id']}: {len(sessions)} sessions between {a} and {b}.",
        "user_name": a,
        "background": f"I am an AI that remembers the conversations between {a} and {b}.",
        "session_context": f"chat session between {a} and {b}",
        "sessions": sessions,
        "questions": questions,
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--conversations", default="conv-26,conv-30", help="comma-separated sample ids, or 'all'")
    ap.add_argument("--per-conversation", type=int, default=40, help="questions per conversation (0 = all)")
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--out", type=Path, default=HERE / "locomo")
    ap.add_argument("--cache", type=Path, default=HERE / ".cache")
    args = ap.parse_args()

    data = fetch(args.cache)
    wanted = None if args.conversations == "all" else set(args.conversations.split(","))
    args.out.mkdir(parents=True, exist_ok=True)
    for old in args.out.glob("*.json"):
        old.unlink()
    for s in data:
        if wanted is not None and s["sample_id"] not in wanted:
            continue
        sc = convert(s, args.per_conversation, args.seed)
        path = args.out / f"{sc['id']}.json"
        path.write_text(json.dumps(sc, ensure_ascii=False, indent=1), encoding="utf-8")
        cats: dict = {}
        for q in sc["questions"]:
            cats[q["category"]] = cats.get(q["category"], 0) + 1
        print(f"{path}: {len(sc['sessions'])} sessions, {sum(len(x['turns']) for x in sc['sessions'])} turns, {len(sc['questions'])} questions {cats}")


if __name__ == "__main__":
    main()
