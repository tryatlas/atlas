//! Present AWS event frames and SSE as the app's Chat Completions stream.
//! Errors and truncated replies stop the turn before a tool can run.
use super::request::{Api, Request};
use aws_smithy_eventstream::frame::{DecodedFrame, MessageFrameDecoder};
use base64::{engine::general_purpose::STANDARD, Engine};
use bytes::BytesMut;
use serde_json::{json, Value};

use super::{replay::History, stream_parts::Parts};
use std::collections::HashSet;

fn finish(reason: &str, calls: &[Value]) -> Result<&'static str, String> {
    let mut ids = HashSet::new();
    for call in calls {
        let id = call["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("Missing Bedrock tool ID.")?;
        if !ids.insert(id) {
            return Err("Duplicate Bedrock tool ID.".into());
        }
        let f = &call["function"];
        if f["name"].as_str().is_none_or(|s| s.trim().is_empty())
            || !f["arguments"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .is_some_and(|v| v.is_object())
        {
            return Err("Invalid Bedrock tool name or arguments.".into());
        }
    }
    match reason {
        "completed" if !calls.is_empty() => Ok("tool_calls"),
        "completed" => Ok("stop"),
        "tool_use" | "tool_calls" if !calls.is_empty() => Ok("tool_calls"),
        "stop" | "end_turn" | "stop_sequence" if calls.is_empty() => Ok("stop"),
        "max_tokens" | "max_output_tokens" | "length" | "model_context_window_exceeded" => {
            Err("Bedrock reached the token limit before completing the reply.".into())
        }
        "content_filtered" | "content_filter" | "guardrail_intervened" | "refusal" => {
            Err("Bedrock filtered the reply.".into())
        }
        _ => Err("Invalid or incomplete Bedrock stop reason or tool batch.".into()),
    }
}

fn usage(u: &Value) -> Value {
    let count = |keys: &[&str]| keys.iter().find_map(|k| u[*k].as_u64()).unwrap_or(0);
    let read = count(&["cacheReadInputTokens", "cache_read_input_tokens"]);
    let write = count(&["cacheWriteInputTokens", "cache_creation_input_tokens"]);
    let input = count(&["input_tokens", "inputTokens", "prompt_tokens"])
        .saturating_add(read)
        .saturating_add(write);
    let output = count(&["output_tokens", "outputTokens", "completion_tokens"]);
    let mut result = json!({"prompt_tokens":input,"completion_tokens":output,"total_tokens":input.saturating_add(output)});
    for (src, dst) in [
        ("input_tokens_details", "prompt_tokens_details"),
        ("output_tokens_details", "completion_tokens_details"),
    ] {
        if let Some(details) = u.get(src).or_else(|| u.get(dst)) {
            result[dst] = details.clone();
        }
    }
    if read > 0 || write > 0 {
        result["prompt_tokens_details"] = json!({"cached_tokens":read,"cache_write_tokens":write});
    }
    result
}
fn tool(id: &Value, name: &Value, args: String) -> Value {
    json!({"id":id,"type":"function","function":{"name":name,"arguments":args}})
}

fn error(v: &Value) -> String {
    v.pointer("/error/message")
        .or_else(|| v.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("Bedrock did not complete the request.")
        .chars()
        .take(400)
        .collect()
}

fn responses_stop(v: &Value) -> Result<&'static str, String> {
    match v["status"].as_str() {
        Some("completed") => Ok("completed"),
        Some("incomplete")
            if v.pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                == Some("content_filter") =>
        {
            Err("Bedrock filtered the reply.".into())
        }
        Some("incomplete") => {
            Err("Bedrock returned an incomplete reply. Check the output token limit.".into())
        }
        _ => Err(error(v)),
    }
}
/// GPT-OSS on Runtime places reasoning before the answer in the text field.
#[derive(Default)]
struct Answer {
    prefix: Option<String>,
}

impl Answer {
    fn new(model: &str) -> Self {
        Self {
            prefix: (model.starts_with("openai.gpt-oss-") && model.contains(':')).then(String::new),
        }
    }

    fn push(&mut self, piece: &str) -> String {
        let Some(buffer) = self.prefix.as_mut() else {
            return piece.to_string();
        };
        buffer.push_str(piece);
        // Runtime can send a separate block for each reasoning delta. Only
        // switch to passthrough once the first answer text has arrived.
        while let Some(block) = buffer.trim_start().strip_prefix("<reasoning>") {
            let Some((_, rest)) = block.split_once("</reasoning>") else {
                return String::new();
            };
            let consumed = buffer.len() - rest.trim_start().len();
            buffer.drain(..consumed);
        }
        if "<reasoning>".starts_with(buffer.trim_start()) {
            return String::new();
        }
        self.prefix.take().unwrap_or_default()
    }
    fn finalize(self) -> Result<String, String> {
        let pending = self.prefix.unwrap_or_default();
        if pending.trim_start().starts_with("<reasoning>") {
            return Err(
                "Bedrock stopped during reasoning. Retry with a larger token budget.".into(),
            );
        }
        Ok(pending)
    }
}

pub(super) fn completion(req: &Request, raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut v: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    if !v["error"].is_null() {
        return Err(error(&v));
    }
    if req.api == Api::Chat {
        let choice = v
            .pointer_mut("/choices/0")
            .ok_or("Missing Bedrock Chat choice.")?;
        let calls = choice["message"]["tool_calls"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        finish(choice["finish_reason"].as_str().unwrap_or_default(), calls)?;
        if let Some(Value::String(text)) = choice.pointer_mut("/message/content") {
            let mut answer = Answer::new(&req.model);
            *text = answer.push(text);
            text.push_str(&answer.finalize()?);
        }
        return serde_json::to_vec(&v).map_err(|e| e.to_string());
    }
    let (parts, stop) = if req.api == Api::Responses {
        (&v["output"], responses_stop(&v)?)
    } else if let Some(parts) = v.pointer("/output/message/content") {
        (
            parts,
            v["stopReason"]
                .as_str()
                .ok_or("Missing Converse stop reason.")?,
        )
    } else {
        (
            &v["content"],
            v["stop_reason"]
                .as_str()
                .ok_or("Missing Messages stop reason.")?,
        )
    };
    let parts = parts.as_array().ok_or("Missing Bedrock output.")?;
    let (text, calls) = convert(parts)?;
    let reason = finish(stop, &calls)?;
    req.history.remember(&calls, parts);
    let mut message = json!({"role":"assistant","content":text});
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    serde_json::to_vec(&json!({
        "id":v["id"].as_str().unwrap_or("bedrock"),"object":"chat.completion","model":req.model,"created":0,
        "choices":[{"index":0,"message":message,"finish_reason":reason}],"usage":usage(&v["usage"])
    })).map_err(|e|e.to_string())
}

fn convert(parts: &[Value]) -> Result<(String, Vec<Value>), String> {
    let mut text = String::new();
    let mut calls = Vec::new();
    for part in parts {
        if let Some(t) = part["text"].as_str() {
            text.push_str(t);
        } else if let Some(call) = part.get("toolUse") {
            calls.push(tool(
                &call["toolUseId"],
                &call["name"],
                call["input"].to_string(),
            ));
        } else if part["type"] == "tool_use" {
            calls.push(tool(&part["id"], &part["name"], part["input"].to_string()));
        } else if part["type"] == "function_call" {
            calls.push(tool(
                &part["call_id"],
                &part["name"],
                part["arguments"]
                    .as_str()
                    .ok_or("Missing Responses arguments.")?
                    .into(),
            ));
        } else if part["type"] == "function" {
            calls.push(part.clone());
        } else if part["type"] == "message" {
            for block in part["content"].as_array().into_iter().flatten() {
                if let Some(t) = block["text"].as_str().or_else(|| block["refusal"].as_str()) {
                    text.push_str(t);
                }
            }
        }
    }
    Ok((text, calls))
}
pub(crate) struct Stream {
    mantle: bool,
    api: Api,
    model: String,
    pending: BytesMut,
    frames: MessageFrameDecoder,
    answer: Answer,
    history: History,
    parts: Parts,
    data: String,
    counts: Value,
    reason: Option<String>,
    ended: bool,
}

impl Stream {
    pub(super) fn new(req: &Request) -> Self {
        Self {
            api: req.api,
            mantle: req.url.starts_with("https://bedrock-mantle."),
            model: req.model.clone(),
            pending: BytesMut::new(),
            frames: MessageFrameDecoder::new(),
            answer: Answer::new(&req.model),
            history: req.history.clone(),
            parts: Parts::default(),
            data: String::new(),
            counts: json!({}),
            reason: None,
            ended: false,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        if matches!(self.api, Api::Invoke | Api::Converse) {
            self.pending.extend_from_slice(bytes);
            while let DecodedFrame::Complete(frame) = self
                .frames
                .decode_frame(&mut self.pending)
                .map_err(|e| e.to_string())?
            {
                let field = |name: &str| match frame
                    .headers()
                    .iter()
                    .find(|h| h.name().as_str() == name)
                    .and_then(|h| h.value().as_string().ok())
                {
                    Some(value) => value.as_str(),
                    None => "",
                };
                let kind = field(":event-type");
                let mut event: Value =
                    serde_json::from_slice(frame.payload()).map_err(|e| e.to_string())?;
                if field(":message-type") != "event" {
                    return Err(error(&event));
                }
                if self.api == Api::Invoke {
                    let payload = STANDARD
                        .decode(
                            event["bytes"]
                                .as_str()
                                .ok_or("Missing InvokeModel payload.")?,
                        )
                        .map_err(|e| e.to_string())?;
                    event = serde_json::from_slice(&payload).map_err(|e| e.to_string())?;
                    if let Some((kind, inner)) = event.as_object().and_then(|o| {
                        o.iter().find(|(k, _)| {
                            k.starts_with("contentBlock")
                                || matches!(k.as_str(), "messageStop" | "metadata")
                        })
                    }) {
                        self.event(kind, inner, &mut out)?;
                    } else {
                        self.event("", &event, &mut out)?;
                    }
                } else {
                    self.event(kind, &event, &mut out)?;
                }
            }
        } else {
            // Count both a partial line and all data lines in the current event.
            // Scan only incoming bytes, including when a long line is fragmented.
            const MAX_EVENT: usize = 8 * 1024 * 1024;
            for fragment in bytes.split_inclusive(|&b| b == b'\n') {
                if self.pending.len() + self.data.len() + fragment.len() > MAX_EVENT {
                    return Err("Bedrock SSE event exceeds 8 MiB.".into());
                }
                self.pending.extend_from_slice(fragment);
                if !fragment.ends_with(b"\n") {
                    continue;
                }
                let raw = self.pending.split();
                let line = std::str::from_utf8(&raw)
                    .map_err(|e| e.to_string())?
                    .trim_end_matches(['\r', '\n']);
                if let Some(data) = line.strip_prefix("data:") {
                    self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
                    self.data.push('\n');
                } else if line.is_empty() && !self.data.is_empty() {
                    let data = std::mem::take(&mut self.data);
                    if data.trim() == "[DONE]" {
                        if self.api == Api::Chat {
                            self.ended = true;
                        }
                    } else if !data.trim().is_empty() {
                        if self.ended {
                            return Err("Unexpected data after Bedrock completion.".into());
                        }
                        let event = serde_json::from_str(&data).map_err(|e| e.to_string())?;
                        self.event("", &event, &mut out)?;
                    }
                }
            }
        }
        Ok(out)
    }

    fn emit(&self, delta: Value, reason: Option<&str>, out: &mut Vec<u8>) -> Result<(), String> {
        let mut chunk = json!({"id":"bedrock","object":"chat.completion.chunk","created":0,"model":self.model,
            "choices":[{"index":0,"delta":delta,"finish_reason":reason}]});
        if reason.is_some() && self.counts.as_object().is_some_and(|o| !o.is_empty()) {
            chunk["usage"] = usage(&self.counts);
        }
        out.extend_from_slice(b"data: ");
        serde_json::to_writer(&mut *out, &chunk).map_err(|e| e.to_string())?;
        out.extend_from_slice(b"\n\n");
        Ok(())
    }

    pub(super) fn event(&mut self, kind: &str, e: &Value, out: &mut Vec<u8>) -> Result<(), String> {
        let kind = e["type"].as_str().unwrap_or(kind);
        if !e["error"].is_null() || kind == "error" || kind == "response.failed" {
            return Err(error(e));
        }
        for u in [&e["usage"], &e["message"]["usage"], &e["response"]["usage"]] {
            if let (Some(dst), Some(src)) = (self.counts.as_object_mut(), u.as_object()) {
                dst.extend(src.clone());
            }
        }
        if self.api == Api::Chat {
            let Some(choice) = e.pointer("/choices/0") else {
                // Mantle can close cleanly after the usage-only event without [DONE].
                if self.mantle
                    && self.reason.is_some()
                    && e["choices"].as_array().is_some_and(Vec::is_empty)
                    && e["usage"]["total_tokens"].is_u64()
                {
                    self.ended = true;
                }
                return Ok(());
            };
            if self.reason.is_some() {
                return Err("Unexpected choice after Bedrock finish.".into());
            }
            let mut delta = choice["delta"].clone();
            if let Some(t) = delta["content"].as_str() {
                delta["content"] = json!(self.answer.push(t));
            }
            if let Some(calls) = delta.as_object_mut().and_then(|d| d.remove("tool_calls")) {
                self.parts.chat(&calls)?;
            }
            self.reason = choice["finish_reason"].as_str().map(String::from);
            if !delta.is_null() {
                self.emit(delta, None, out)?;
            }
            return Ok(());
        }
        let text = self.parts.event(kind, e)?;
        if let Some(t) = text {
            self.emit(json!({"content":t}), None, out)?;
        }
        match kind {
            "message_delta" => self.reason = e["delta"]["stop_reason"].as_str().map(String::from),
            "message_stop" => self.ended = true,
            "messageStop" => {
                self.reason = e["stopReason"].as_str().map(String::from);
                self.ended = true;
            }
            "response.completed" | "response.incomplete" => {
                self.reason = Some(responses_stop(&e["response"])?.to_owned());
                self.ended = true;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn end(mut self) -> Result<Vec<u8>, String> {
        if !self.ended || !self.pending.is_empty() || !self.data.is_empty() {
            return Err("Bedrock reply ended before the final event.".into());
        }
        let reason = self
            .reason
            .as_deref()
            .ok_or("Missing Bedrock finish reason.")?;
        let parts = std::mem::take(&mut self.parts).finish()?;
        let (_, mut calls) = convert(&parts)?;
        let reason = finish(reason, &calls)?;
        let tail = std::mem::take(&mut self.answer).finalize()?;
        self.history.remember(&calls, &parts);
        let mut out = Vec::new();
        if !tail.is_empty() {
            self.emit(json!({"content":tail}), None, &mut out)?;
        }
        if !calls.is_empty() {
            for (i, call) in calls.iter_mut().enumerate() {
                call["index"] = json!(i);
            }
            self.emit(json!({"tool_calls":calls}), None, &mut out)?;
        }
        self.emit(json!({}), Some(reason), &mut out)?;
        out.extend_from_slice(b"data: [DONE]\n\n");
        Ok(out)
    }
}
