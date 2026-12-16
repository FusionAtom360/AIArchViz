//! Calls the real provider with the key in Windows Credential Manager. Ignored
//! by default: it needs the network and costs money. `scripted.rs` runs the
//! same conversation without either.
//!
//! `cargo test -p archviz-agent --test it live:: -- --ignored --nocapture`

use crate::common;

use archviz_agent::{
    AgentBackend, AgentError, OpenAi, Request, Turn, estimate_tokens, read_api_key,
};

/// The real adapter, printing what it was asked to do.
struct Printed(OpenAi);

impl AgentBackend for Printed {
    fn provider(&self) -> &str {
        self.0.provider()
    }

    fn model(&self) -> &str {
        self.0.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let turn = self.0.complete(request)?;
        println!(
            "  [model call: estimated {} tokens, provider counted {:?}]",
            estimate_tokens(request),
            self.0.last_prompt_tokens()
        );
        for call in &turn.calls {
            println!("  tool {} {}", call.name, call.arguments);
        }
        Ok(turn)
    }
}

#[test]
#[ignore = "calls OpenAI with the stored key"]
fn three_scripted_edits_and_a_question_on_the_ambiguous_one() {
    let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
    let backend = Printed(OpenAi::new(key, archviz_agent::OPENAI_MODEL));
    println!("model: {}", backend.model());
    common::three_edits_and_a_question(Box::new(backend), "live");
}
