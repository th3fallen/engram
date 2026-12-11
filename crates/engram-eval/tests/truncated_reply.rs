//! Evidence for the lead: how engram-text's JSON helpers treat a real truncated extraction reply
//! (qwen3:30b, run7 hal/h6: the first fact's `text` string never closes, output hit 4096 tokens).

#[test]
fn truncated_reply_is_mistaken_for_a_complete_empty_list() {
    let reply = include_str!("fixtures/truncated_30b_reply.txt");
    let v = engram_text::extract_json(reply).expect("extract_json finds something");
    println!("extract_json -> {v}");
    let salvaged = engram_text::salvage_json_array_items(reply);
    println!("salvage_json_array_items -> {} items", salvaged.len());
    // The first balanced value in the text is the first fact's `"causes": []`, which
    // engram-core's facts_from_reply treats as a complete (empty) fact list -> no retry.
    assert_eq!(v, serde_json::json!([]));
}
