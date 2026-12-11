//! Compile-time guarantee: every public Engine future is `Send`, so servers can await them
//! directly inside `tokio::spawn` / axum handlers.
use engram_core::Engine;
use engram_types::*;

fn assert_send<T: Send>(_: T) {}

#[allow(dead_code, unreachable_code, unused_variables, clippy::diverging_sub_expression)]
fn engine_futures_are_send(e: &Engine) {
    assert_send(e.retain("b", RetainRequest::default()));
    assert_send(e.retain_batch("b", RetainBatchRequest::default()));
    assert_send(e.recall("b", RecallRequest::default()));
    assert_send(e.reflect("b", ReflectRequest::default()));
    assert_send(e.consolidate("b"));
    assert_send(e.run_background_once());
    assert_send(e.create_mental_model("b", MentalModelCreate::default()));
    assert_send(e.refresh_mental_model("b", Uuid::nil()));
    assert_send(e.update_memory("b", Uuid::nil(), MemoryUpdate::default()));
    assert_send(e.list_memories("b", MemoryFilter::default(), None, Page::default()));
}

#[test]
fn compiles() {}
