//! The OpenAI adapter (D-17): the Responses API with function tools (the
//! reasoning models take no tools on Chat Completions). It logs nothing, and
//! no error it returns holds the key.

use std::time::Duration;

use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{AgentBackend, AgentError, Message, REPLY_TOKENS, Request, Secret, ToolCall, Turn};

/// The only address the app sends the key to.
pub const OPENAI_URL: &str = "https://api.openai.com/v1";
/// The pinned model (9.7: evaluation results are per model identifier).
pub const OPENAI_MODEL: &str = "gpt-6-luna";

/// The longest one model call may take.
const TIMEOUT: Duration = Duration::from_secs(120);
/// The most of a reply that is read.
const MAX_BODY_BYTES: u64 = 4 * 1024 * 1024;

pub struct OpenAi {
    key: Secret,
    model: String,
    base_url: String,
    http: ureq::Agent,
    prompt_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

impl OpenAi {
    /// The tokens the provider counted in the last request, to check the
    /// budget's estimate against.
    pub fn last_prompt_tokens(&self) -> Option<u64> {
        self.prompt_tokens
    }

    /// The tokens the provider counted in the last reply.
    pub fn last_output_tokens(&self) -> Option<u64> {
        self.output_tokens
    }

    pub fn new(key: Secret, model: &str) -> Self {
        // TLS and root certificates are Windows' own.
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            // A redirect would carry the request elsewhere.
            .max_redirects(0)
            .build();
        OpenAi {
            key,
            model: model.to_string(),
            base_url: OPENAI_URL.to_string(),
            http: config.new_agent(),
            prompt_tokens: None,
            output_tokens: None,
        }
    }

    /// The app's backend: the pinned model with the stored key.
    pub fn from_credential_manager() -> Result<Self, AgentError> {
        Ok(OpenAi::new(crate::read_api_key()?, OPENAI_MODEL))
    }

    /// For tests against a local server. Anything but the real address or
    /// loopback is refused, so the key cannot be sent elsewhere.
    pub fn with_base_url(mut self, url: &str) -> Result<Self, AgentError> {
        let loopback = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|rest| rest.split('/').next())
            .is_some_and(|port| port.parse::<u16>().is_ok());
        if url != OPENAI_URL && !loopback {
            return Err(AgentError::Provider(
                "the key is only sent to OpenAI".to_string(),
            ));
        }
        self.base_url = url.to_string();
        Ok(self)
    }

    /// The identifiers of the models the key can use.
    pub fn list_models(&self) -> Result<Vec<String>, AgentError> {
        let response = self
            .http
            .get(format!("{}/models", self.base_url))
            .header("Authorization", self.bearer())
            .call();
        let body = self.read(response)?;
        let mut ids: Vec<String> = body["data"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        Ok(ids)
    }

    fn bearer(&self) -> String {
        format!("Bearer {}", self.key.expose())
    }

    /// The body of a successful reply, or the failure with anything that
    /// looks like a key taken out.
    fn read(
        &self,
        response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value, AgentError> {
        let mut response = response.map_err(|e| self.failed(&e.to_string()))?;
        let status = response.status();
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_string()
            .map_err(|e| self.failed(&e.to_string()))?;
        let body: Option<Value> = serde_json::from_str(&body).ok();
        if !status.is_success() {
            let message = body
                .as_ref()
                .and_then(|b| b["error"]["message"].as_str())
                .unwrap_or("no message");
            return Err(self.failed(&format!("HTTP {}: {message}", status.as_u16())));
        }
        body.ok_or_else(|| self.failed("the reply was not JSON"))
    }

    fn failed(&self, why: &str) -> AgentError {
        AgentError::Provider(redact(why, self.key.expose()))
    }
}

/// `text` without the key, and without any word that holds part of one: the
/// provider quotes a masked key in its own messages.
fn redact(text: &str, key: &str) -> String {
    let text = if key.is_empty() {
        text.to_string()
    } else {
        text.replace(key, "[key]")
    };
    let words: Vec<&str> = text
        .split(' ')
        .map(|w| if w.contains("sk-") { "[key]" } else { w })
        .collect();
    words.join(" ").chars().take(500).collect()
}

/// A message as Responses input items: a tool call and its result are items
/// of their own. The model's reasoning is not sent back.
fn wire_items(message: &Message) -> Vec<Value> {
    match message {
        Message::User(text) => vec![json!({"role": "user", "content": text})],
        Message::ToolResult { call_id, content } => {
            vec![json!({"type": "function_call_output", "call_id": call_id, "output": content})]
        }
        Message::Assistant { text, calls } => {
            let said = (!text.is_empty()).then(|| json!({"role": "assistant", "content": text}));
            said.into_iter()
                .chain(calls.iter().map(|c| {
                    json!({"type": "function_call", "call_id": c.id,
                        "name": c.name, "arguments": c.arguments})
                }))
                .collect()
        }
    }
}

impl AgentBackend for OpenAi {
    fn provider(&self) -> &str {
        "openai"
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let input: Vec<Value> = request.messages.iter().flat_map(wire_items).collect();
        let mut body = json!({
            "model": self.model,
            "instructions": request.system,
            "input": input,
            "max_output_tokens": REPLY_TOKENS,
            // Not kept by OpenAI for later retrieval.
            "store": false,
        });
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    // Strict mode would refuse optional fields; calls are
                    // checked against the full schema here anyway.
                    json!({
                        "type": "function",
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                        "strict": false,
                    })
                })
                .collect();
        }
        let response = self
            .http
            .post(format!("{}/responses", self.base_url))
            .header("Authorization", self.bearer())
            .header("Content-Type", "application/json")
            .send(body.to_string());
        let reply = self.read(response)?;
        self.prompt_tokens = reply["usage"]["input_tokens"].as_u64();
        self.output_tokens = reply["usage"]["output_tokens"].as_u64();
        if reply["status"] == "incomplete" {
            return Err(self.failed("the reply was cut off at the token limit"));
        }
        let output = reply["output"]
            .as_array()
            .filter(|_| reply["status"] == "completed")
            .ok_or_else(|| self.failed("the reply holds no answer"))?;
        let mut turn = Turn::default();
        for item in output {
            match item["type"].as_str() {
                Some("message") => {
                    for part in item["content"].as_array().into_iter().flatten() {
                        let said = part["text"].as_str().or_else(|| part["refusal"].as_str());
                        turn.text.push_str(said.unwrap_or_default());
                    }
                }
                Some("function_call") => {
                    let call = (|| {
                        Some(ToolCall {
                            id: item["call_id"].as_str()?.to_string(),
                            name: item["name"].as_str()?.to_string(),
                            arguments: item["arguments"].as_str()?.to_string(),
                        })
                    })();
                    turn.calls.push(
                        call.ok_or_else(|| self.failed("a tool call in the reply is malformed"))?,
                    );
                }
                _ => {}
            }
        }
        Ok(turn)
    }
}
