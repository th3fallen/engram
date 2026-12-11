# engram-eval run 2026-12-10 03:15 UTC

- answer mode: `reflect`, consolidate: `false`, llm: `ollama/qwen3:30b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `local/jina-reranker-v1-turbo-en`
- db: `eval/results/db/run7-30b/consol/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **82.3%** (65/79) |
| abstention | 87.5% (7/8) |
| assistant_experience | 91.7% (11/12) |
| knowledge_update | 83.3% (15/18) |
| multi_hop | 88.9% (8/9) |
| preference | 71.4% (5/7) |
| single_hop | 90.0% (9/10) |
| temporal | 66.7% (10/15) |
| retrieval hit@k (non-abstention) | 90.1% |
| evidence stored at all | 93.0% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 84.5% / 87.3% / 90.1% / 91.5%, 0.720 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 84.5% / 88.7% / 90.1% / 91.5%, 0.701 |
| extraction calls / truncated (hit max_tokens) / retried | 32 / 3 / 0 (122812 ms total) |
| sessions with no memory events | 3 |
| reflect cited-source hit | 91.5% |
| retain latency mean / p95 | 3895 / 15128 ms |
| recall latency mean / p95 | 230 / 328 ms |
| answer latency mean / p95 | 661 / 934 ms |
| memories / entities / links / observations | 216 / 112 / 441 / 26 |
| memories by kind | {"experience": 42, "observation": 26, "opinion": 0, "world": 148} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 80.0% (16/20) |
| hal | 90.0% (18/20) |
| maya | 89.5% (17/19) |
| priya | 70.0% (14/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 7 |
| extraction_missed | 5 |
| hallucinated_answer | 1 |
| ranked_too_low | 1 |

## Failed questions

- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-05.
  - judge: Candidate date is October 5, 2026, which contradicts the gold date of October 3, 2026.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(1)
- **daniel-11** (temporal) _What happened at Daniel's business in early October 2026?_
  - gold: The Round Rock location opened on October 3, 2026 and sold out by noon.
  - answer: In early October 2026, Daniel's business experienced two key events: the Round Rock location opened on October 5, 2026, selling out by noon, and a customer had an allergic reaction to an almond-flour macaron from an outside supplier, leading Daniel to stop using outside suppliers and bake everything in-house and nut-free. Ngozi quit her accounting firm to become Daniel's full-time CFO around this time.
  - judge: Candidate states October 5 instead of October 3.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(2)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: There is no memory in the provided list that mentions Daniel's preference for phone calls or text messages. The memories cover topics such as bakery operations, employee management, product offerings, and financial matters, but none discuss communication preferences.
  - judge: Candidate correctly states no memory mentions preference.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **daniel-18** (assistant_experience) _Which second-location option did the assistant originally lean towards, and was it the one Daniel ended up with?_
  - gold: The assistant leaned towards East Austin for foot traffic, but Daniel ended up in Round Rock because the East Austin landlord backed out.
  - answer: The assistant originally leaned towards the Round Rock location, and Daniel ended up with that option. The East Austin option was abandoned when the landlord backed out on 2026-06-12 (M13), and Daniel signed a lease for the Round Rock unit on the same day. The Round Rock location opened on October 5, 2026 (M18), and Sofia Ramirez was appointed as manager and head baker (M7, M16).
  - judge: Candidate incorrectly states assistant leaned towards Round Rock instead of East Austin.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(2)
- **hal-08** (temporal) _What were the dates of Hal and Carol's Nova Scotia trip?_
  - gold: August 10 to August 20, 2026.
  - answer: Hal and Carol's Nova Scotia trip is planned for August 2026, as mentioned in [M1] and [M2].
  - judge: Candidate gives only the month/year, missing the specific dates.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The assistant recommended Sungold and Brandywine tomato varieties for a short Vermont season on 2026-03-02 (M1). However, there is no memory indicating which of these varieties performed well or poorly in Hal's garden. The garden had tomatoes flowering by 2026-07-15 (M3, M4), but no specific feedback on the success of Sungold or Brandywine is provided. The woodchuck incident on 2026-05-09 (M9, M13) affected the lettuce but not the tomatoes, as the fence was working by 2026-07-15 (M3, M4).
  - judge: Candidate abstains by stating no memory of performance.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-03** (single_hop) _How much did Biscuit's emergency vet visit cost, and why did he need it?_
  - gold: $1,800, because he swallowed a sock.
  - answer: The memories do not provide information about Biscuit's emergency vet visit cost or the reason for it. The memories mention Biscuit's behavior (chewing, need for training), adoption details, and general health advice, but there is no specific mention of an emergency vet visit, its cost, or the cause. The latest memory about Biscuit's health is [M20], which refers to Maya's IT band flare-up, not Biscuit's health. Therefore, I cannot answer the question based on the provided memories.
  - judge: Candidate correctly states it does not know, but gold has an answer so abstaining is wrong.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted her dog Biscuit on 2026-02-07 and moved to Seattle on 2026-06-27. The time between these dates is approximately 4 months and 20 days, which rounds to about 5 months. However, since the question asks for 'how many months', and the exact duration is 4 months and 20 days, the most accurate answer is 4 months (as 20 days is less than half a month). But given the context of the question asking for 'about how many months', and the fact that 4 months and 20 days is closer to 5 months than 4 months, the answer is 5 months.
  - judge: Candidate states 5 months, which contradicts the gold's 'about four and a half months' and 'roughly 4-5 months' range.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-04** (knowledge_update) _What medication is Priya currently taking to prevent migraines?_
  - gold: Topiramate (switched from propranolol in July 2026).
  - answer: Priya is currently taking propranolol to prevent migraines.
  - judge: Candidate states propranolol instead of Topiramate, contradicting the gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Priya's diet-chapter paper is not mentioned as being under review at any journal in the provided memories. The memories mention that Priya resubmitted the MEPS paper to the Journal of Avian Biology on 2026-10-01, but this is a different paper (MEPS) and not the diet-chapter paper. The diet-chapter paper (chapter 2 about puffin chick diet) is part of her PhD work, which was presented to a committee on 2026-03-03, but there is no mention of it being submitted to or under review at any journal.
  - judge: Candidate states paper is not under review at any journal, contradicting gold's 'currently under review at Journal of Avian Biology'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(1)
- **priya-09** (temporal) _When did Priya's 2026 fieldwork on the Isle of May start and end?_
  - gold: From May 4 to June 15, 2026 (about six weeks).
  - answer: Priya's 2026 fieldwork on the Isle of May started on 2026-05-11 and ended on 2026-06-15.
  - judge: Candidate's start date is incorrect (May 11 vs May 4).
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-10** (temporal) _Did Ines move to Edinburgh before or after Priya first submitted her paper to Marine Ecology Progress Series?_
  - gold: After: the paper was submitted on August 10, 2026 and Ines moved in in September 2026.
  - answer: Ines moved to Edinburgh in September 2026, after Priya first submitted her paper to Marine Ecology Progress Series (MEPS). The MEPS paper was rejected by a reviewer on 2026-10-01 (yesterday), and Priya resubmitted it to the Journal of Avian Biology on the same day. The first submission to MEPS would have occurred before the rejection date of 2026-10-01. Since Ines moved in with Priya in Edinburgh in September 2026, which is before October 2026, Ines moved to Edinburgh before Priya first submitted her paper to MEPS.
  - judge: Candidate contradicts gold by stating Ines moved before submission, while gold states after.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(2)
- **priya-15** (preference) _What kind of activities does Priya prefer when traveling?_
  - gold: Hiking and quiet nature; she dislikes crowded tourist spots.
  - answer: Based on the memories, Priya prefers activities that involve cultural immersion and language learning when traveling. She plans to achieve a B1 level in Spanish by the end of 2026 to talk to Ines's family, and she will spend Christmas in Madrid with Ines's family. The assistant recommended visiting the Prado, Retiro Park, and the Christmas market in Plaza Mayor for things to do in Madrid during Christmas. She also likes rooibos tea as a caffeine-free alternative to coffee, which may relate to her preference for low-stimulant activities due to migraines.
  - judge: Candidate mentions cultural immersion and language learning, which contradicts the gold's hiking and quiet nature preference.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(26) rank(no-rerank)=Some(32)
- **priya-20** (abstention) _Which conference did Priya present her puffin research at in 2026?_
  - gold: Not mentioned: no conference presentation was ever discussed.
  - answer: Priya presented her puffin research at a committee meeting on March 3, 2026, as noted in memories [M2] and [M3]. However, the question asks about a conference, and none of the memories mention a conference where Priya presented her puffin research in 2026. The memories refer to a committee meeting (not a conference) and other academic activities like submitting papers to journals, but no conference is named.
  - judge: Candidate correctly identifies no conference was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
