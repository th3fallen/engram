//! Mental models: standing questions whose synthesised answers are kept fresh.

use engram_types::*;

use crate::Engine;
use crate::llm_json::{JsonReply, call_json};
use crate::prompts;
use crate::util::{describe_time, format_memory_line, json_str, json_strings, parse_label, truncate_chars};

const NO_MEMORIES: &str = "_No relevant memories yet._";

impl Engine {
    pub(crate) async fn create_mental_model_impl(&self, bank_id: &str, req: MentalModelCreate) -> Result<MentalModel> {
        let bank = self.require_bank(bank_id).await?;
        let name = req.name.trim().to_string();
        let question = req.question.trim().to_string();
        if name.is_empty() {
            return Err(Error::Invalid("mental model name must not be empty".into()));
        }
        if question.is_empty() {
            return Err(Error::Invalid("mental model question must not be empty".into()));
        }
        let now = Utc::now();
        let mut model = MentalModel {
            id: new_id(),
            bank_id: bank_id.to_string(),
            name,
            question,
            content: String::new(),
            source_ids: Vec::new(),
            auto_refresh: req.auto_refresh.unwrap_or(self.config.mental_models.auto_refresh),
            stale: true,
            filter: req.filter,
            last_refreshed_at: None,
            created_at: now,
            updated_at: now,
        };
        match self.synthesize_model(&bank, &model).await {
            Ok((content, sources)) => {
                model.content = content;
                model.source_ids = sources;
                model.stale = false;
                model.last_refreshed_at = Some(Utc::now());
            }
            Err(e) => {
                // Keep the model (stale) so a later refresh can fill it in.
                tracing::warn!(error = %e, "mental model generation failed; saved as stale");
            }
        }
        model.updated_at = Utc::now();
        self.deps.store.upsert_mental_model(&model).await?;
        Ok(model)
    }

    pub(crate) async fn refresh_mental_model_impl(&self, bank_id: &str, id: Uuid) -> Result<MentalModel> {
        let bank = self.require_bank(bank_id).await?;
        let model = self
            .deps
            .store
            .get_mental_model(bank_id, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("mental model {id} not found")))?;
        self.refresh_model(&bank, model).await
    }

    async fn refresh_model(&self, bank: &Bank, mut model: MentalModel) -> Result<MentalModel> {
        let (content, sources) = self.synthesize_model(bank, &model).await?;
        model.content = content;
        model.source_ids = sources;
        model.stale = false;
        let now = Utc::now();
        model.last_refreshed_at = Some(now);
        model.updated_at = now;
        self.deps.store.upsert_mental_model(&model).await?;
        Ok(model)
    }

    /// Refresh every auto-refresh model that is stale and not refreshed too recently.
    pub(crate) async fn refresh_due_models(&self, bank: &Bank) -> Result<Vec<Uuid>> {
        let models = self.deps.store.list_mental_models(&bank.id).await?;
        let now = Utc::now();
        let min = chrono::Duration::seconds(self.config.mental_models.min_refresh_interval_secs.min(i64::MAX as u64) as i64);
        let mut refreshed = Vec::new();
        for m in models {
            let due = m.auto_refresh && m.stale && m.last_refreshed_at.is_none_or(|t| now - t >= min);
            if !due {
                continue;
            }
            let id = m.id;
            match self.refresh_model(bank, m).await {
                Ok(_) => refreshed.push(id),
                Err(e) => tracing::warn!(error = %e, bank = %bank.id, model = %id, "mental model refresh failed"),
            }
        }
        Ok(refreshed)
    }

    /// Recall over the model's question, then let the LLM write the standing answer.
    async fn synthesize_model(&self, bank: &Bank, model: &MentalModel) -> Result<(String, Vec<Uuid>)> {
        let recall = self
            .recall_impl(
                &bank.id,
                RecallRequest {
                    query: model.question.clone(),
                    filter: model.filter.clone(),
                    budget: Some(Budget::High),
                    max_tokens: Some(self.config.reflect.max_tokens),
                    top_k: Some(self.config.recall.default_top_k.max(30)),
                    ..Default::default()
                },
            )
            .await?;
        let memories: Vec<Memory> = recall.results.into_iter().map(|h| h.memory).collect();
        if memories.is_empty() {
            return Ok((NO_MEMORIES.to_string(), Vec::new()));
        }
        let mut user = format!("MENTAL MODEL: {}\nQUESTION: {}\n", model.name, model.question);
        if !model.content.trim().is_empty() {
            user.push_str(&format!("\nPREVIOUS VERSION (update it; drop anything no longer supported):\n{}\n", model.content.trim()));
        }
        user.push_str(&format!("\nMEMORIES ({}):\n", memories.len()));
        for (i, m) in memories.iter().enumerate() {
            user.push_str(&format_memory_line(&format!("M{}", i + 1), m));
            user.push('\n');
        }
        let req = LlmRequest::new(prompts::mental_model_system(&bank.background, &describe_time(Utc::now())), user)
            .with_schema(prompts::mental_model_schema())
            .temperature(self.config.llm.temperature);
        let (content, labels) = match call_json(self.deps.llm.as_ref(), req).await? {
            JsonReply::Json(v) => {
                let content = json_str(&v, "content")
                    .or_else(|| json_str(&v, "answer"))
                    .map(str::to_string)
                    .ok_or_else(|| Error::Llm("mental model reply had no `content`".into()))?;
                (content, json_strings(v.get("sources")))
            }
            JsonReply::Unparsed(raw) if !raw.trim().is_empty() => {
                tracing::warn!(reply = %truncate_chars(&raw, 120), "mental model reply was not JSON; using it as markdown");
                (raw.trim().to_string(), Vec::new())
            }
            JsonReply::Unparsed(_) => return Err(Error::Llm("empty mental model reply".into())),
        };
        let mut sources: Vec<Uuid> = Vec::new();
        for l in labels {
            if let Some(m) = parse_label(&l, 'M').and_then(|i| memories.get(i))
                && !sources.contains(&m.id) {
                    sources.push(m.id);
                }
        }
        if sources.is_empty() {
            sources = memories.iter().map(|m| m.id).collect();
        }
        Ok((content, sources))
    }
}
