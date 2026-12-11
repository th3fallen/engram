use super::*;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn bank_json(id: &str) -> serde_json::Value {
    json!({
        "id": id, "name": id, "background": "", "disposition": {"skepticism":3,"literalism":3,"empathy":3},
        "metadata": {}, "created_at": "2026-12-09T10:00:00Z", "updated_at": "2026-12-09T10:00:00Z"
    })
}

fn memory_json(id: &str, text: &str) -> serde_json::Value {
    json!({
        "id": id, "bank_id": "b", "kind": "world", "text": text,
        "mentioned_at": "2026-12-09T10:00:00Z", "proof_count": 1, "entities": [], "tags": [],
        "metadata": {}, "consolidated": false,
        "created_at": "2026-12-09T10:00:00Z", "updated_at": "2026-12-09T10:00:00Z"
    })
}

const MID: &str = "0193a000-0000-7000-8000-000000000001";

#[tokio::test]
async fn health_and_auth_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .and(header("authorization", "Bearer secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":"ok","version":"0.1.0"})))
        .mount(&server)
        .await;
    let c = EngramClient::new(format!("{}/", server.uri()), Some("secret".into()));
    let h = c.health().await.unwrap();
    assert_eq!(h.status, "ok");
    assert_eq!(h.version, "0.1.0");
}

#[tokio::test]
async fn banks_crud() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/banks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"banks":[bank_json("a"), bank_json("b")]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks"))
        .and(body_partial_json(json!({"id":"new","name":"New"})))
        .respond_with(ResponseTemplate::new(201).set_body_json(bank_json("new")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "bank": bank_json("a"),
            "stats": {"memories_by_kind":{"world":2},"total_memories":2,"entities":1,"documents":0,"links":0,"mental_models":0,"unconsolidated":2}
        })))
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1/banks/a"))
        .and(body_partial_json(json!({"background":"bg"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(bank_json("a")))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/banks/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":true})))
        .mount(&server)
        .await;

    let c = EngramClient::new(server.uri(), None);
    assert_eq!(c.list_banks().await.unwrap().len(), 2);
    let created = c
        .create_bank("new", BankUpsert { name: Some("New".into()), ..Default::default() })
        .await
        .unwrap();
    assert_eq!(created.id, "new");
    let shown = c.get_bank("a").await.unwrap();
    assert_eq!(shown.stats.total_memories, 2);
    c.update_bank("a", BankUpsert { background: Some("bg".into()), ..Default::default() }).await.unwrap();
    assert!(c.delete_bank("a").await.unwrap());
}

#[tokio::test]
async fn error_codes_are_mapped() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/missing"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"error":{"code":"not_found","message":"bank 'missing' not found"}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/retain"))
        .respond_with(
            ResponseTemplate::new(422).set_body_json(json!({"error":{"code":"blocked","message":"secret found"}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/reflect"))
        .respond_with(ResponseTemplate::new(502).set_body_json(json!({"error":{"code":"llm_error","message":"down"}})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks"))
        .respond_with(ResponseTemplate::new(401).set_body_string("nope"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/config"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&server)
        .await;

    let c = EngramClient::new(server.uri(), None);
    match c.get_bank("missing").await {
        Err(Error::NotFound(m)) => assert!(m.contains("missing")),
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        c.retain("b", RetainRequest { content: Some("x".into()), ..Default::default() }).await,
        Err(Error::Blocked(_))
    ));
    assert!(matches!(c.reflect("b", ReflectRequest::new("q")).await, Err(Error::Llm(m)) if m == "down"));
    assert!(matches!(c.list_banks().await, Err(Error::Unauthorized)));
    assert!(matches!(c.config().await, Err(Error::Other(m)) if m.contains("boom")));
}

#[tokio::test]
async fn connection_refused_is_error() {
    let c = EngramClient::new("http://127.0.0.1:1", None);
    let e = c.health().await.unwrap_err();
    assert!(e.to_string().contains("127.0.0.1:1"), "{e}");
}

#[tokio::test]
async fn retain_recall_reflect() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/retain"))
        .and(body_partial_json(json!({"content":"Alice likes Rust","infer":false,"tags":["t"]})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "bank_id":"b","memories":[{"id":MID,"text":"Alice likes Rust","kind":"world","event":"ADD","entities":[]}],
            "entities":[],"redactions":[]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/retain/batch"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"results":[{"bank_id":"b","memories":[],"entities":[]}]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/recall"))
        .and(body_partial_json(json!({"query":"rust","top_k":3})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results":[{"memory":memory_json(MID,"Alice likes Rust"),"score":0.9,
                        "sources":[{"strategy":"semantic","rank":1,"score":0.8}]}],
            "entities":[],"total_tokens":5
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/reflect"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "answer":"Yes","sources":[memory_json(MID,"Alice likes Rust")],"opinions":[],"mental_models":[],"queries":["rust"]
        })))
        .mount(&server)
        .await;

    let c = EngramClient::new(server.uri(), None);
    let r = c
        .retain(
            "b",
            RetainRequest {
                content: Some("Alice likes Rust".into()),
                infer: Some(false),
                tags: vec!["t".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(r.memories.len(), 1);
    assert_eq!(r.memories[0].id.to_string(), MID);
    let b = c.retain_batch("b", RetainBatchRequest { items: vec![RetainRequest::default()] }).await.unwrap();
    assert_eq!(b.results.len(), 1);
    let hits = c.recall("b", RecallRequest { top_k: Some(3), ..RecallRequest::new("rust") }).await.unwrap();
    assert_eq!(hits.results[0].memory.text, "Alice likes Rust");
    let ans = c.reflect("b", ReflectRequest::new("does alice like rust?")).await.unwrap();
    assert_eq!(ans.answer, "Yes");
    assert_eq!(ans.sources.len(), 1);
}

#[tokio::test]
async fn memories_endpoints() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/b/memories"))
        .and(query_param("kind", "world,opinion"))
        .and(query_param("user_id", "u1"))
        .and(query_param("tag", "a,b"))
        .and(query_param("q", "rust lang"))
        .and(query_param("limit", "5"))
        .and(query_param("offset", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"memories":[memory_json(MID,"x")],"total":11})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/banks/b/memories/{MID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(memory_json(MID, "x")))
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path(format!("/v1/banks/b/memories/{MID}")))
        .and(body_partial_json(json!({"text":"y"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(memory_json(MID, "y")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/banks/b/memories/{MID}/history")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"history":[{
            "id":MID,"bank_id":"b","memory_id":MID,"action":"UPDATE","old_text":"x","new_text":"y",
            "actor":"api","created_at":"2026-12-09T10:00:00Z"}]})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v1/banks/b/memories/{MID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":true})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/banks/b/memories"))
        .and(query_param("all", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":7})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/banks/b/memories"))
        .and(query_param("user_id", "u1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":2})))
        .mount(&server)
        .await;

    let c = EngramClient::new(server.uri(), None);
    let q = MemoryQuery {
        kinds: Some(vec![MemoryKind::World, MemoryKind::Opinion]),
        user_id: Some("u1".into()),
        tags: Some(vec!["a".into(), "b".into()]),
        q: Some("rust lang".into()),
        limit: Some(5),
        offset: Some(10),
        ..Default::default()
    };
    let list = c.list_memories("b", &q).await.unwrap();
    assert_eq!(list.total, 11);
    let id: Uuid = MID.parse().unwrap();
    assert_eq!(c.get_memory("b", id).await.unwrap().text, "x");
    let upd = c.update_memory("b", id, MemoryUpdate { text: Some("y".into()), ..Default::default() }).await.unwrap();
    assert_eq!(upd.text, "y");
    let h = c.memory_history("b", id).await.unwrap();
    assert_eq!(h[0].new_text.as_deref(), Some("y"));
    assert!(c.delete_memory("b", id).await.unwrap());
    assert_eq!(c.delete_memories("b", &MemoryQuery::default(), true).await.unwrap(), 7);
    let by_user = MemoryQuery { user_id: Some("u1".into()), ..Default::default() };
    assert_eq!(c.delete_memories("b", &by_user, false).await.unwrap(), 2);
}

#[tokio::test]
async fn entities_documents_models_maintenance() {
    let server = MockServer::start().await;
    let entity = json!({"id":MID,"bank_id":"b","name":"Alice","entity_type":"person","aliases":[],
        "mention_count":2,"first_seen":"2026-12-09T10:00:00Z","last_seen":"2026-12-09T10:00:00Z","metadata":{}});
    let doc = json!({"id":"doc 1","bank_id":"b","content":"hello","metadata":{},
        "created_at":"2026-12-09T10:00:00Z","updated_at":"2026-12-09T10:00:00Z"});
    let model = json!({"id":MID,"bank_id":"b","name":"prefs","question":"What?","content":"stuff","source_ids":[],
        "auto_refresh":true,"stale":false,"filter":{},"created_at":"2026-12-09T10:00:00Z","updated_at":"2026-12-09T10:00:00Z"});

    Mock::given(method("GET"))
        .and(path("/v1/banks/b/entities"))
        .and(query_param("q", "ali"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"entities":[entity.clone()]})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/banks/b/entities/{MID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"entity":entity.clone(),"memories":[],"related":[{"entity":entity.clone(),"count":3}]})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/b/graph"))
        .and(query_param("limit", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"nodes":[{"id":MID,"label":"Alice","entity_type":"person","count":2}],"edges":[]})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/b/documents"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"documents":[doc.clone()]})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/b/documents/doc%201"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"document":doc.clone(),"memories":[]})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/banks/b/documents/doc%201"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":true})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/banks/b/mental-models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"mental_models":[model.clone()]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/mental-models"))
        .and(body_partial_json(json!({"name":"prefs","question":"What?"})))
        .respond_with(ResponseTemplate::new(201).set_body_json(model.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/banks/b/mental-models/{MID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(model.clone()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/banks/b/mental-models/{MID}/refresh")))
        .respond_with(ResponseTemplate::new(200).set_body_json(model.clone()))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v1/banks/b/mental-models/{MID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"deleted":true})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/consolidate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bank_id":"b","processed":4,"created":1,"updated":1,"unchanged":2})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/banks/b/documents/doc%201/reprocess"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bank_id":"b","document_id":"doc 1","memories":[],"entities":[]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/background/run"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"consolidation":[],"refreshed_models":[MID]})))
        .mount(&server)
        .await;

    let c = EngramClient::new(server.uri(), None);
    let id: Uuid = MID.parse().unwrap();
    assert_eq!(c.list_entities("b", Some("ali"), None, None).await.unwrap()[0].name, "Alice");
    assert_eq!(c.get_entity("b", id).await.unwrap().related[0].count, 3);
    assert_eq!(c.entity_graph("b", Some(10)).await.unwrap().nodes.len(), 1);
    assert_eq!(c.list_documents("b", None, None).await.unwrap().len(), 1);
    assert_eq!(c.get_document("b", "doc 1").await.unwrap().document.content, "hello");
    assert_eq!(c.reprocess_document("b", "doc 1").await.unwrap().document_id.as_deref(), Some("doc 1"));
    assert!(c.delete_document("b", "doc 1").await.unwrap());
    assert_eq!(c.list_mental_models("b").await.unwrap().len(), 1);
    let m = c
        .create_mental_model("b", MentalModelCreate { name: "prefs".into(), question: "What?".into(), ..Default::default() })
        .await
        .unwrap();
    assert_eq!(m.content, "stuff");
    c.get_mental_model("b", id).await.unwrap();
    c.refresh_mental_model("b", id).await.unwrap();
    assert!(c.delete_mental_model("b", id).await.unwrap());
    assert_eq!(c.consolidate("b").await.unwrap().processed, 4);
    assert_eq!(c.run_background().await.unwrap().refreshed_models, vec![id]);
}

#[test]
fn segment_encoding() {
    assert_eq!(encode_segment("a b/c"), "a%20b%2Fc");
    assert_eq!(encode_segment("user-42:x.y_z"), "user-42:x.y_z");
}
