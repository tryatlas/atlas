//! Rig's Chat dialect carries function calls but has no field for the
//! provider's signed assistant blocks. Keep those on the model instance.
//! Never add them to a Chat delta, user-visible message or trace.
use serde_json::Value;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(super) struct History(Arc<Mutex<Vec<Turn>>>);

struct Turn {
    calls: Vec<Value>,
    parts: Vec<Value>,
}

impl History {
    pub fn remember(&self, calls: &[Value], parts: &[Value]) {
        if calls.is_empty()
            || !parts.iter().any(|p| {
                p.get("reasoningContent").is_some()
                    || matches!(
                        p["type"].as_str(),
                        Some("reasoning" | "thinking" | "redacted_thinking")
                    )
            })
        {
            return;
        }
        self.0.lock().unwrap().push(Turn {
            calls: calls.to_vec(),
            parts: parts.to_vec(),
        });
    }

    pub fn original(&self, message: &Value) -> Result<Option<Vec<Value>>, String> {
        let Some(calls) = message["tool_calls"]
            .as_array()
            .filter(|calls| !calls.is_empty())
        else {
            return Ok(None);
        };
        let history = self.0.lock().unwrap();
        let Some(turn) = history.iter().rev().find(|t| {
            t.calls
                .iter()
                .any(|a| calls.iter().any(|b| a["id"] == b["id"]))
        }) else {
            return Ok(None);
        };
        let args = |c: &Value| {
            let a = &c["function"]["arguments"];
            if let Some(s) = a.as_str() {
                serde_json::from_str::<Value>(s).ok()
            } else {
                Some(a.clone())
            }
        };
        if turn.calls.len() != calls.len()
            || turn.calls.iter().zip(calls).any(|(a, b)| {
                a["id"] != b["id"]
                    || a["function"]["name"] != b["function"]["name"]
                    || args(a) != args(b)
            })
        {
            return Err("Bedrock tool history changed. Start a new conversation.".into());
        }
        Ok(Some(turn.parts.clone()))
    }
}
