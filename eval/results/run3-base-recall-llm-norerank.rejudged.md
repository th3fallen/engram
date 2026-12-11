# engram-eval run 2026-12-10 02:50 UTC

- answer mode: `recall-llm`, consolidate: `false`, llm: `ollama/qwen3:8b`, judge: `ollama/qwen3:30b`, embedder: `local/bge-small-en-v1.5`, reranker: `none`
- db: `eval/results/db/run3/base/engram.db`

| metric | value |
|---|---|
| **overall accuracy** | **70.9%** (56/79) |
| abstention | 75.0% (6/8) |
| assistant_experience | 33.3% (4/12) |
| knowledge_update | 66.7% (12/18) |
| multi_hop | 66.7% (6/9) |
| preference | 85.7% (6/7) |
| single_hop | 90.0% (9/10) |
| temporal | 86.7% (13/15) |
| retrieval hit@k (non-abstention) | 87.3% |
| evidence stored at all | 94.4% |
| top-50 reranked: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.586 |
| top-50 no-rerank: hit@3 / @5 / @10 / @20, MRR | 70.4% / 81.7% / 87.3% / 90.1%, 0.586 |
| sessions with no memory events | 0 |
| retain latency mean / p95 | 3113 / 4573 ms |
| recall latency mean / p95 | 10 / 11 ms |
| answer latency mean / p95 | 186 / 312 ms |
| memories / entities / links / observations | 217 / 101 / 364 / 0 |
| memories by kind | {"experience": 14, "observation": 0, "opinion": 0, "world": 203} |
| errors | 0 |

## By scenario

| scenario | accuracy |
|---|---|
| daniel | 75.0% (15/20) |
| hal | 70.0% (14/20) |
| maya | 52.6% (10/19) |
| priya | 85.0% (17/20) |

## Auto-classified failure causes

| cause | count |
|---|---|
| answer_reasoning | 12 |
| extraction_missed | 4 |
| hallucinated_answer | 2 |
| ranked_too_low | 4 |
| retrieval_missed | 1 |

## Failed questions

- **daniel-04** (knowledge_update) _Where is Daniel's second bakery location?_
  - gold: Round Rock (the East Austin option fell through when the landlord backed out).
  - answer: Daniel is considering opening a second bakery location in East Austin, specifically on East Cesar Chavez, due to strong foot traffic and a younger crowd.
  - judge: Candidate states East Austin as current option, but gold states it fell through and Round Rock is the location.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **daniel-08** (knowledge_update) _When did Daniel's second location open?_
  - gold: October 3, 2026 (originally planned for September, delayed by permits).
  - answer: Daniel's second location opened on 2026-10-01.
  - judge: Candidate date (2026-10-01) differs from gold date (October 3, 2026)
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(5) rank(no-rerank)=Some(5)
- **daniel-12** (multi_hop) _Who runs Daniel's Round Rock location, and where did she work before joining Crumb & Co.?_
  - gold: Sofia Ramirez; she previously ran the pastry program at a hotel in San Antonio.
  - answer: Sofia runs Daniel's Round Rock location. Before joining Crumb & Co., she worked as a Head Baker at Crumb & Co.
  - judge: Candidate incorrectly states she worked at Crumb & Co. before joining Crumb & Co.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(44) rank(no-rerank)=Some(44)
- **daniel-15** (preference) _Does Daniel prefer phone calls or text messages?_
  - gold: Text; he hates phone calls.
  - answer: The memories do not mention Daniel's preference for phone calls or text messages.
  - judge: Candidate abstains but gold has answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **daniel-16** (assistant_experience) _Which point-of-sale system did the assistant recommend to Daniel?_
  - gold: Toast (over Square).
  - answer: The assistant did not recommend a specific point-of-sale system to Daniel. However, Daniel's bakery currently uses Square, and there is mention of considering a switch, but no recommendation was made.
  - judge: Candidate abstains instead of providing the recommended system.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(12) rank(no-rerank)=Some(12)
- **hal-05** (knowledge_update) _How many grandchildren does Hal have?_
  - gold: Three: Owen, Mia and Hazel (born November 14, 2026).
  - answer: Hal has two grandchildren. One is Hazel, born on 2026-11-14, and the other is a baby due in November 2026.
  - judge: Candidate states two grandchildren, contradicting the gold's three.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(10) rank(no-rerank)=Some(10)
- **hal-11** (multi_hop) _Which of the tomato varieties the assistant recommended did well, and which did poorly?_
  - gold: Sungold did very well; Brandywine did poorly because it got blight.
  - answer: The assistant recommended Sungold and Brandywine, but there is no information on which variety did well or poorly.
  - judge: Candidate states no information on which variety did well or poorly, contradicting the gold answer.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(11) rank(no-rerank)=Some(11)
- **hal-16** (assistant_experience) _What did the assistant recommend to keep the woodchuck out of Hal's garden?_
  - gold: A hardware cloth (or welded wire) fence about 3-4 feet tall with the bottom buried about 12 inches deep and bent outward.
  - answer: The assistant did not recommend anything specifically to keep the woodchuck out of Hal's garden. The memories only mention that Hal has no woodchuck in his garden.
  - judge: Candidate contradicts the gold by claiming no recommendation was made when gold specifies one.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-17** (assistant_experience) _Which car did the assistant lean towards when Hal was choosing a new car?_
  - gold: The Toyota RAV4 Hybrid (over the Honda CR-V Hybrid).
  - answer: The assistant leaned towards the Toyota RAV4 Hybrid and the Honda CR-V Hybrid as strong options for Hal's next car.
  - judge: Candidate mentions both cars but incorrectly states the assistant leaned towards both, not specifically the RAV4 over the CR-V as per gold.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **hal-18** (assistant_experience) _What tool did the assistant suggest Hal use to choose a Medicare Part D plan?_
  - gold: The official Medicare Plan Finder on medicare.gov.
  - answer: The assistant did not suggest a specific tool for Hal to choose a Medicare Part D plan.
  - judge: Candidate states it did not suggest a tool, contradicting the gold answer which specifies the tool.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **hal-19** (abstention) _What is the name of Hal's son?_
  - gold: Not mentioned: Hal only mentioned a daughter, Rebecca; no son was ever mentioned.
  - answer: The memories do not mention the name of Hal's son.
  - judge: Candidate incorrectly states a son was mentioned when gold says no son was mentioned.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **maya-02** (single_hop) _What breed is Maya's dog?_
  - gold: A border collie mix (two years old when adopted).
  - answer: The breed of Maya's dog is not mentioned in the provided memories.
  - judge: Candidate correctly states the information was not mentioned.
  - cause: `retrieval_missed`; hit@k=Some(false) stored=Some(true) rank(rerank)=None rank(no-rerank)=None
- **maya-05** (knowledge_update) _Where does Maya currently work?_
  - gold: Tidewater Robotics, as a senior engineer (she left Lumen Health in May 2026).
  - answer: The memories do not provide information about where Maya currently works.
  - judge: [override: abstained on answerable question] Candidate correctly states lack of information.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(6) rank(no-rerank)=Some(6)
- **maya-06** (knowledge_update) _What are Maya's current dietary restrictions?_
  - gold: She is pescatarian: she eats fish but no meat (she was vegetarian until mid-2026).
  - answer: Maya is currently eating fish again, so she is not strictly vegetarian or pescatarian. However, she is still not eating meat.
  - judge: Candidate contradicts the gold by stating she is not pescatarian.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(2) rank(no-rerank)=Some(2)
- **maya-10** (temporal) _Which happened first: Maya's sister Lena visiting her, or Maya running her half marathon?_
  - gold: Lena's visit (mid-April 2026) happened first; the half marathon was on May 17, 2026.
  - answer: Maya running her half marathon happened first, as she completed the Portland Rose Half Marathon on 2026-05-17, while Lena's visit is not mentioned in the memories.
  - judge: Candidate states half marathon happened first, contradicting gold's order.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(4) rank(no-rerank)=Some(4)
- **maya-11** (temporal) _About how many months after adopting her dog did Maya move to Seattle?_
  - gold: About four and a half months (adopted February 7, moved June 27, 2026); answers of roughly 4-5 months are correct.
  - answer: Maya adopted Biscuit before moving to Seattle, but the exact date of adoption is not mentioned. Therefore, it is not possible to determine how many months after adopting her dog Maya moved to Seattle.
  - judge: Candidate abstains instead of providing the required key information.
  - cause: `ranked_too_low`; hit@k=Some(false) stored=Some(true) rank(rerank)=Some(46) rank(no-rerank)=Some(46)
- **maya-13** (multi_hop) _Where and when is Maya's sister getting married?_
  - gold: Lena's wedding is in Lisbon in June 2027.
  - answer: Maya's sister, Lena, is getting married in Lisbon in June 2027. The wedding is scheduled for 2026-11-02.
  - judge: Candidate states wedding date as 2026-11-02, contradicting gold's June 2027.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(3) rank(no-rerank)=Some(3)
- **maya-15** (assistant_experience) _Which training plan did the assistant recommend for Maya's first half marathon?_
  - gold: The Hal Higdon Novice (Novice 1) 12-week half-marathon plan.
  - answer: The assistant did not explicitly recommend a training plan for Maya's first half marathon. However, Maya decided to follow a compressed version of the Hansons Marathon Method beginner plan.
  - judge: Candidate contradicts gold by stating a different plan was recommended.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-17** (assistant_experience) _What fish recipe did the assistant suggest to Maya?_
  - gold: Miso-glazed salmon (broiled, served with rice and bok choy).
  - answer: The assistant suggested an easy salmon recipe to Maya.
  - judge: Candidate lacks specific recipe name and details from gold answer.
  - cause: `extraction_missed`; hit@k=Some(false) stored=Some(false) rank(rerank)=None rank(no-rerank)=None
- **maya-18** (abstention) _What is the name of Maya's cat?_
  - gold: Not mentioned: Maya never mentioned having a cat (she has a dog, Biscuit).
  - answer: The memories do not mention the name of Maya's cat.
  - judge: Candidate incorrectly states 'Maya's cat' when gold says she has a dog, not a cat.
  - cause: `hallucinated_answer`; hit@k=None stored=None rank(rerank)=None rank(no-rerank)=None
- **priya-05** (knowledge_update) _Which journal is Priya's diet-chapter paper currently under review at?_
  - gold: Journal of Avian Biology (it was rejected by Marine Ecology Progress Series).
  - answer: Priya's diet-chapter paper was published in Marine Ecology Progress Series.
  - judge: Candidate states paper was published in Marine Ecology Progress Series, contradicting gold's 'under review at Journal of Avian Biology (rejected by Marine Ecology Progress Series)'.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(7) rank(no-rerank)=Some(7)
- **priya-16** (assistant_experience) _Which R package did the assistant recommend for Priya's zero-inflated count data?_
  - gold: glmmTMB.
  - answer: The assistant did not explicitly recommend an R package for Priya's zero-inflated count data. However, Priya is using the glmmTMB package for her modelling work.
  - judge: Candidate states the package name but incorrectly claims the assistant did not recommend it, contradicting the gold answer.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
- **priya-17** (assistant_experience) _What jacket did the assistant recommend for Priya's fieldwork?_
  - gold: A Paramo Velez jacket.
  - answer: The assistant did not recommend a specific jacket for Priya's fieldwork.
  - judge: Candidate abstains instead of providing the correct jacket name.
  - cause: `answer_reasoning`; hit@k=Some(true) stored=Some(true) rank(rerank)=Some(1) rank(no-rerank)=Some(1)
