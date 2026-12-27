use crate::error::LlmError;
use crate::model::LlmRequest;
use crate::ports::LlmClient;

pub async fn llm_contract<L: LlmClient>(llm: &L) {
    let req = LlmRequest {
        system: "You explain chess.".into(),
        prompt: "Why was Nf3 a mistake?".into(),
        max_tokens: 100,
    };
    let resp = llm.complete(req).await.expect("complete");
    assert!(!resp.text.is_empty(), "a reply has text");
    assert!(resp.input_tokens > 0, "input tokens are reported");
    assert!(resp.output_tokens > 0, "output tokens are reported");

    let empty = LlmRequest {
        system: String::new(),
        prompt: "  ".into(),
        max_tokens: 100,
    };
    assert!(
        matches!(llm.complete(empty).await, Err(LlmError::InvalidRequest(_))),
        "an empty prompt is rejected before any call"
    );
}
