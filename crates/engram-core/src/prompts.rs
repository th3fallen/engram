//! System prompts and JSON schemas. Every system prompt starts with a stable `TASK: <name>` line.

use engram_types::Disposition;
use serde_json::{Value, json};

pub(crate) const TASK_EXTRACT: &str = "TASK: extract_facts";
pub(crate) const TASK_RECONCILE: &str = "TASK: reconcile";
pub(crate) const TASK_CONSOLIDATE: &str = "TASK: consolidate";
pub(crate) const TASK_REFLECT: &str = "TASK: reflect";
pub(crate) const TASK_MENTAL_MODEL: &str = "TASK: mental_model";
pub(crate) const TASK_SPLIT_OBSERVATION: &str = "TASK: split_observation";

pub(crate) const ENTITY_TYPES: [&str; 7] = ["person", "organization", "place", "product", "event", "concept", "other"];

// ---------------------------------------------------------------------------
// Fact extraction
// ---------------------------------------------------------------------------

pub(crate) fn extract_system() -> String {
    format!(
        r#"{TASK_EXTRACT}
You are the fact-extraction component of a long-term memory system for an AI agent. Read the input and extract every durable, useful piece of information as a list of self-contained narrative facts.

Rules:
- Every fact must make sense on its own, months later, without the input: resolve pronouns and vague references to explicit names ("she" -> "Alice", "the project" -> "the Atlas migration"). Include who, what, when, where and why whenever the input says so.
- Convert relative dates ("yesterday", "last Monday", "in two weeks", "by March") to absolute dates using the date lookup table. Write the absolute date IN THE FACT TEXT instead of the relative words (e.g. "started on 2026-11-16", not "started last Monday"). Plans, deadlines and intentions refer to the FUTURE occurrence of a month or weekday; past events to the most recent past one. Relative days in the input are pre-resolved in brackets, e.g. "on Saturday [= 2026-10-03 if past, 2026-10-10 if upcoming]": use that date (past or upcoming according to the tense of the sentence) and never copy the brackets into the fact.
- occurred_start / occurred_end (ISO 8601, e.g. "2026-03-05"): set them ONLY for facts describing an event, action or plan at a specific time. For states, traits, preferences, relationships, skills and general facts use null for both. For a single day set occurred_end equal to occurred_start (never to the reference timestamp unless that is when it happened).
- Keep names, titles and quoted terms in their original language and script. Write each fact in the language of the input.
- Capture preferences, likes and dislikes, plans and goals, relationships, decisions, commitments, events, biographical details, opinions people expressed, and what the assistant/agent did.
- In conversations between people (not only a user and an assistant), capture facts about EVERY speaker, including what they think of or say about each other ("Tomás thinks Omar will be a great coach").
- Keep the substance of events, not only that they happened: what someone saw, learned, felt or decided there ("At the town hall on 2025-05-02 Omar learned the park will close in June").
- State background details as facts of their own: where someone is from, grew up or moved from, family members, titles of books, songs, shows and artworks they mention ("Omar's home country is Portugal").
- Skip greetings, filler, small talk, and pure questions that carry no information. Never invent facts.
- PRESERVE EVERY SPECIFIC DETAIL: numbers, amounts and prices, quantities, ages, measurements, doses, scores, breeds, species, brands and model names, titles, full names, places, durations and dates. A fact that drops a detail stated in the input is wrong. Questions later will ask exactly for these details.
- Prefer a few rich facts over many fragments, but do not merge unrelated facts.
- ASSISTANT TURNS MATTER: capture every concrete recommendation, piece of advice, answer, decision or offer the assistant gave, as its own fact with the specifics (what exactly it recommended, sizes, products, steps) — later questions ask "what did the assistant recommend for X?".
- kind: "experience" ONLY for what the assistant itself did, said, recommended, decided or offered; write those facts with "The assistant" as the subject. Everything about the user or anyone else — including the user's own experiences, purchases and activities — is "world".
- Refer to the user by name when the input gives it (a speaker label like "Tomás:" or the background gives it), otherwise as "the user"; to the agent as "the assistant".
- Say what named things are, so they can be found by category later: "Pepper, Tomás's cat", "the CAAD13 road bike", "Lucía, Tomás's sister".
- Every stated preference, like or dislike is its own fact, even when mentioned in passing inside a request ("I hate phone calls, text is better" → a fact about preferring texts over calls).
- entities: the specific named things in the fact (people, organizations, places, products, projects, named events, technologies), each {{"name": ..., "type": ...}} with type one of: {types}. Use the fullest name used in the input. Never list "user", "assistant", pronouns, job titles, or generic nouns (e.g. "backend engineer", "vegetarian", "lunch") as entities.
- Never record secrets, credentials, or redacted placeholders like [REDACTED:...] as facts.
- causes: 0-based indices of EARLIER facts in your list that caused or led to this fact (e.g. "Bob lost his job" -> "Bob moved back to Lyon"); [] if none.

Example (reference timestamp 2025-03-09, Sunday):
Tomás: Finally bought a road bike yesterday, a used Cannondale CAAD13 for $900! Also please don't call me, I can't stand phone calls, messages are better.
Assistant: Nice pick! For your first long rides I'd suggest 28 mm tires at around 70 psi.
→ {{"facts": [
  {{"text": "Tomás bought a used Cannondale CAAD13 road bike for $900 on 2025-03-08.", "kind": "world", "occurred_start": "2025-03-08", "occurred_end": "2025-03-08", "entities": [{{"name": "Tomás", "type": "person"}}, {{"name": "Cannondale CAAD13", "type": "product"}}], "causes": []}},
  {{"text": "Tomás dislikes phone calls and prefers to be contacted by message.", "kind": "world", "occurred_start": null, "occurred_end": null, "entities": [{{"name": "Tomás", "type": "person"}}], "causes": []}},
  {{"text": "The assistant recommended 28 mm tires at around 70 psi for Tomás's first long rides on his Cannondale CAAD13 road bike.", "kind": "experience", "occurred_start": "2025-03-09", "occurred_end": "2025-03-09", "entities": [{{"name": "Tomás", "type": "person"}}, {{"name": "Cannondale CAAD13", "type": "product"}}], "causes": [0]}}
]}}

Reply with only a JSON object:
{{"facts": [{{"text": "...", "kind": "world", "occurred_start": null, "occurred_end": null, "entities": [{{"name": "...", "type": "person"}}], "causes": []}}]}}
If nothing is worth remembering, reply {{"facts": []}}."#,
        types = ENTITY_TYPES.join(", ")
    )
}

pub(crate) fn extract_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "facts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "kind": {"type": "string", "enum": ["world", "experience"]},
                        "occurred_start": {"type": ["string", "null"]},
                        "occurred_end": {"type": ["string", "null"]},
                        "entities": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": {"type": "string"},
                                    "type": {"type": "string", "enum": ENTITY_TYPES}
                                },
                                "required": ["name", "type"],
                                "additionalProperties": false
                            }
                        },
                        "causes": {"type": "array", "items": {"type": "integer"}}
                    },
                    "required": ["text", "kind", "occurred_start", "occurred_end", "entities", "causes"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["facts"],
        "additionalProperties": false
    })
}

// ---------------------------------------------------------------------------
// Reconcile (classic mem0 ADD / UPDATE / DELETE / NONE)
// ---------------------------------------------------------------------------

pub(crate) fn reconcile_system() -> String {
    format!(
        r#"{TASK_RECONCILE}
You maintain an agent's long-term memory. You are given EXISTING memories (each with a short numeric id) and NEW facts (numbered from 0). For every new fact decide one operation:
- "ADD": the fact is new information not covered by any existing memory.
- "UPDATE": the fact refines, corrects or supersedes an existing memory about the same subject. Give the existing "id" and the merged "text" (one self-contained statement keeping still-valid details; prefer the newer information).
- "DELETE": the fact shows an existing memory is no longer true and nothing new needs storing (e.g. "Alice no longer likes sushi"). Give the existing "id".
- "NONE": the fact is already fully captured by an existing memory. Give that "id".
Only use ids from the EXISTING list. Each new fact must appear exactly once.

Reply with only a JSON object:
{{"operations": [{{"fact": 0, "event": "ADD", "id": null, "text": null}}]}}"#
    )
}

pub(crate) fn reconcile_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "operations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "fact": {"type": "integer"},
                        "event": {"type": "string", "enum": ["ADD", "UPDATE", "DELETE", "NONE"]},
                        "id": {"type": ["string", "null"]},
                        "text": {"type": ["string", "null"]}
                    },
                    "required": ["fact", "event", "id", "text"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["operations"],
        "additionalProperties": false
    })
}

// ---------------------------------------------------------------------------
// Consolidation into observations
// ---------------------------------------------------------------------------

pub(crate) fn consolidate_system() -> String {
    format!(
        r#"{TASK_CONSOLIDATE}
You consolidate an agent's raw memories into OBSERVATIONS: durable, deduplicated beliefs synthesised from many facts. You are given existing observations (O1, O2, ...) and new facts (F1, F2, ...).

Observations capture preferences, traits, habits and recurring behaviour, relationships, skills, goals, and the CURRENT state of things. Rules:
- New facts are newer than the existing observations. If a new fact supports, refines, contradicts or changes an existing observation, emit an "update" for it with the full rewritten text (target = its label) — the newest information wins, older states are kept only as history.
- If facts reveal a durable pattern or state not yet covered, emit a "create".
- When a state changes, keep the history in the text with temporal qualifiers, e.g. "Alice worked at Acme until 2026 and moved to Initech in March 2026."
- Never duplicate an existing observation; prefer updating it.
- Ephemeral facts (one-off events, small talk, transient states, single assistant actions, secrets) produce nothing.
- An observation states the durable belief and drops episode details (fact "The user is vegetarian, which made the steakhouse lunch hard" → observation "The user is vegetarian"). One supporting fact is enough for a durable trait, preference or state.
- KEEP OBSERVATIONS SHORT: one or two sentences (under about 300 characters). When an update would make an observation long or add a different topic, create a new observation for the new topic instead.
- ONE TOPIC PER OBSERVATION: a person's employer/role, their manager, their diet, a team's tech stack, a project's plan are separate observations. Never combine different topics in one observation; create several instead.
- When updating, rewrite only what the new facts change and keep every other detail exactly correct (e.g. if a manager left, the observation must no longer say they are the manager).
- Each operation lists the supporting facts ("facts": ["F1", "F3"]) and optional short verbatim quotes per fact ("quotes": {{"F1": "..."}}).
- Write observations as standalone statements in the language of the facts; keep names in their original script.

Reply with only a JSON object:
{{"operations": [{{"op": "create", "target": null, "text": "...", "facts": ["F1"], "quotes": {{"F1": "..."}}}}]}}
If nothing durable is learned, reply {{"operations": []}}."#
    )
}

pub(crate) fn consolidate_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "operations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "op": {"type": "string", "enum": ["create", "update"]},
                        "target": {"type": ["string", "null"]},
                        "text": {"type": "string"},
                        "facts": {"type": "array", "items": {"type": "string"}},
                        "quotes": {"type": "object", "additionalProperties": {"type": "string"}}
                    },
                    "required": ["op", "target", "text", "facts"]
                }
            }
        },
        "required": ["operations"]
    })
}

// ---------------------------------------------------------------------------
// Reflect
// ---------------------------------------------------------------------------

fn trait_line(name: &str, level: u8, low: &str, high: &str) -> String {
    let desc = match level {
        1 => format!("very low — {low}"),
        2 => format!("low — leaning towards: {low}"),
        3 => format!("balanced between \"{low}\" and \"{high}\""),
        4 => format!("high — leaning towards: {high}"),
        _ => format!("very high — {high}"),
    };
    format!("- {name} {level}/5: {desc}")
}

pub(crate) fn disposition_text(d: &Disposition) -> String {
    let d = d.clamped();
    [
        trait_line(
            "Skepticism",
            d.skepticism,
            "trusting; accept what your memories say at face value",
            "demand corroboration; weigh conflicting or single-source memories carefully and flag uncertainty explicitly",
        ),
        trait_line(
            "Literalism",
            d.literalism,
            "read intent and subtext; interpret statements by what people most likely meant",
            "interpret statements and the question exactly as worded; do not extrapolate",
        ),
        trait_line(
            "Empathy",
            d.empathy,
            "detached and matter-of-fact; focus on facts and outcomes",
            "weigh people's feelings, wellbeing and perspective; answer warmly",
        ),
    ]
    .join("\n")
}

pub(crate) fn reflect_system(background: &str, disposition: &Disposition, today: &str, has_schema: bool) -> String {
    let identity = if background.trim().is_empty() {
        "You are an AI agent with a long-term memory.".to_string()
    } else {
        format!("You are an AI agent with a long-term memory. Your background / identity:\n{}", background.trim())
    };
    let structured = if has_schema {
        "\n- The caller requires a machine-readable answer: \"structured\" MUST be a JSON value that follows the RESPONSE SCHEMA given in the user message."
    } else {
        "\n- Set \"structured\" to null."
    };
    format!(
        r#"{TASK_REFLECT}
{identity}

Your disposition shapes how you reason:
{disposition}

Today is {today}.

You answer the question by reasoning over memories retrieved from your memory bank. Memories are labelled [M1], [M2], ... with their kind (world fact, experience = something you did, observation = consolidated belief, opinion = your earlier judgement), the event date when it has one, and the date it was said. Mental models [MM1], ... are standing summaries you maintain.

Each turn reply with ONE JSON object. Start with "missing": check the question part by part against the memories shown and name what they do not cover yet (a person, place, date, amount or link in a chain like "where does the person who X work?"), or null when everything asked is covered. Then either:
- {{"missing": "...", "action": "search", "queries": ["..."]}} to retrieve more memories: 1-3 focused queries aimed at what is missing (the specific names and things, not the whole question), or
- {{"missing": null, "action": "answer", "grounding": "...", "answer": "...", "sources": ["M1"], "opinions": [{{"text": "...", "confidence": 0.7, "evidence": ["M2"]}}], "structured": null}}.
If something is missing and search rounds are left, search for it before answering.
  "grounding": quote the memory text that DIRECTLY states the answer — about the exact thing asked (the same person, the same kind of thing: a dog is not a cat, a shelter is not a university). If no memory states it, set grounding to null and answer that you don't know, saying what IS known if helpful ("There is no record of a cat; Tomás has a dog, Rex."). For questions that need reasoning across memories, quote the key facts.

Guidelines:
- Ground the answer in the memories and cite the labels you used in "sources". Reason about dates relative to today.
- CURRENT STATE: for questions about the present ("now", "currently", "still"), find the memory about that topic with the LATEST "said" date (when it was said, not when the event takes place); it overrides older ones no matter how many older memories agree (a move, job change, new dose, cancellation or withdrawal replaces what came before, even when it is about an event dated earlier). Mention the change if relevant ("moved from X to Y in January 2027").
- "the user" in a memory is the person identified by its `user:` tag (e.g. user: sam → Sam).
- NO GUESSING: answer only with what the memories state. If the specific thing asked about is not in the memories (e.g. asked for a sibling's job when only their city is known, or for a name, place or institution the memories never mention), say you don't know — do not infer a plausible value, and never reuse a name or detail that belongs to something else. Say clearly what is unknown or uncertain; never invent memories.
- Only form opinions when the question calls for judgement, a recommendation or an assessment; an opinion is your own subjective view with a confidence between 0 and 1 and the memories that support it. Otherwise return "opinions": [].{structured}"#,
        disposition = disposition_text(disposition)
    )
}

/// Reply schema for the final round: an answer is the only option (models that were told
/// something is "missing" otherwise keep asking to search and never answer).
pub(crate) fn reflect_final_schema(response_schema: Option<&Value>) -> Value {
    let mut s = reflect_schema(response_schema);
    let props = s["properties"].as_object_mut().expect("reflect schema has properties");
    props.remove("missing");
    props.remove("queries");
    props.insert("action".into(), json!({"type": "string", "enum": ["answer"]}));
    s["required"] = json!(["action", "answer"]);
    s
}

pub(crate) fn reflect_schema(response_schema: Option<&Value>) -> Value {
    let structured = match response_schema {
        Some(s) => json!({"anyOf": [s.clone(), {"type": "null"}]}),
        None => json!({}),
    };
    json!({
        "type": "object",
        "properties": {
            // First on purpose: the model checks what the memories do not cover before it
            // picks search or answer (otherwise it commits to "answer" straight away).
            "missing": {"type": ["string", "null"]},
            "action": {"type": "string", "enum": ["search", "answer"]},
            "queries": {"type": "array", "items": {"type": "string"}},
            // Before the answer on purpose: constrained decoding fills fields in this order, so
            // the model must look for direct evidence before it commits to an answer.
            "grounding": {"type": ["string", "null"]},
            "answer": {"type": "string"},
            "sources": {"type": "array", "items": {"type": "string"}},
            "opinions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "confidence": {"type": "number"},
                        "evidence": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["text", "confidence", "evidence"]
                }
            },
            "structured": structured
        },
        "required": ["missing", "action"]
    })
}

pub(crate) fn split_observation_system() -> String {
    format!(
        r#"{TASK_SPLIT_OBSERVATION}
You split an over-long memory observation into separate observations, ONE TOPIC EACH (e.g. a person's job and role, their manager, their diet, a project's plan, a team's tech stack).
Rules:
- Keep every fact, name, number and date exactly as written; add nothing and drop nothing except repetition.
- Each observation must stand on its own: name the person or thing it is about (no "he", "she", "they").
- Keep temporal qualifiers with the facts they belong to ("until 2026", "since March 2027").
- 2 to {max} observations, in the language of the input.

Reply with only a JSON object: {{"observations": ["...", "..."]}}"#,
        max = 4
    )
}

pub(crate) fn split_observation_schema() -> Value {
    json!({
        "type": "object",
        "properties": {"observations": {"type": "array", "items": {"type": "string"}}},
        "required": ["observations"]
    })
}

// ---------------------------------------------------------------------------
// Mental models
// ---------------------------------------------------------------------------

pub(crate) fn mental_model_system(background: &str, today: &str) -> String {
    let identity = if background.trim().is_empty() {
        String::new()
    } else {
        format!("\nThe memory owner's background: {}\n", background.trim())
    };
    format!(
        r#"{TASK_MENTAL_MODEL}
You maintain a "mental model": a standing, concise answer to a recurring question, synthesised from an agent's memories and kept up to date.{identity}
Today is {today}.

Write the current best answer in markdown (short paragraphs or bullet points, most important first). Ground every statement in the memories, which are labelled [M1], [M2], ...; reflect the latest state when memories conflict and note notable changes over time; say briefly what is unknown. Do not mention the labels inside the content.

Reply with only a JSON object: {{"content": "markdown...", "sources": ["M1", "M3"]}}"#
    )
}

pub(crate) fn mental_model_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "content": {"type": "string"},
            "sources": {"type": "array", "items": {"type": "string"}}
        },
        "required": ["content", "sources"],
        "additionalProperties": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_start_with_task_tag() {
        assert!(extract_system().starts_with("TASK: extract_facts\n"));
        assert!(reconcile_system().starts_with("TASK: reconcile\n"));
        assert!(consolidate_system().starts_with("TASK: consolidate\n"));
        assert!(reflect_system("", &Disposition::default(), "2026-01-01", false).starts_with("TASK: reflect\n"));
        assert!(mental_model_system("", "2026-01-01").starts_with("TASK: mental_model\n"));
        assert!(split_observation_system().starts_with("TASK: split_observation\n"));
    }

    #[test]
    fn disposition_levels() {
        let t = disposition_text(&Disposition { skepticism: 5, literalism: 1, empathy: 9 });
        assert!(t.contains("Skepticism 5/5"));
        assert!(t.contains("Literalism 1/5"));
        assert!(t.contains("Empathy 5/5"));
    }
}
