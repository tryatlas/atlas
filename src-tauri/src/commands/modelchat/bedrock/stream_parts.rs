//! Assemble indexed blocks before exposing any tool calls to Rig.
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Parts {
    blocks: BTreeMap<u64, Value>,
    fragments: BTreeMap<u64, String>,
}

fn append(field: &mut Value, text: &str) {
    if let Value::String(s) = field {
        s.push_str(text);
    } else {
        *field = json!(text);
    }
}

impl Parts {
    pub fn chat(&mut self, calls: &Value) -> Result<(), String> {
        for call in calls.as_array().ok_or("Invalid Chat tool calls.")? {
            let i = call["index"].as_u64().ok_or("Missing Chat tool index.")?;
            let block = self
                .blocks
                .entry(i)
                .or_insert_with(|| json!({"type":"function","function":{}}));
            if let Some(id) = call["id"].as_str().filter(|s| !s.is_empty()) {
                if !block["id"].is_null() && block["id"] != id {
                    return Err("Conflicting Chat tool IDs.".into());
                }
                block["id"] = json!(id);
            }
            for key in ["name", "arguments"] {
                if let Some(text) = call["function"][key].as_str() {
                    append(&mut block["function"][key], text);
                }
            }
        }
        Ok(())
    }

    fn start(&mut self, i: u64, block: Value) -> Result<(), String> {
        if self.blocks.insert(i, block).is_some() {
            return Err("Bedrock reused a content block index.".into());
        }
        Ok(())
    }

    fn final_item(&mut self, i: u64, item: &Value) -> Result<(), String> {
        if item["type"] == "function_call" {
            if let Some(prev) = self.blocks.get(&i) {
                if prev["call_id"] != item["call_id"] || prev["name"] != item["name"] {
                    return Err("Conflicting Responses tool call.".into());
                }
            }
            if let Some(args) = item["arguments"].as_str() {
                self.final_args(i, args)?;
            }
        }
        self.blocks.insert(i, item.clone());
        Ok(())
    }

    fn final_args(&mut self, i: u64, args: &str) -> Result<(), String> {
        if let Some(prev) = self.fragments.get(&i) {
            if !prev.is_empty()
                && prev != args
                && serde_json::from_str::<Value>(prev).ok()
                    != serde_json::from_str::<Value>(args).ok()
            {
                return Err("Conflicting Responses arguments.".into());
            }
        }
        self.fragments.insert(i, args.to_string());
        Ok(())
    }

    pub fn event<'a>(&mut self, kind: &str, e: &'a Value) -> Result<Option<&'a str>, String> {
        let i = ["index", "contentBlockIndex", "output_index"]
            .iter()
            .find_map(|k| e[*k].as_u64())
            .unwrap_or(0);
        let d = &e["delta"];
        match kind {
            "response.output_text.delta" | "response.refusal.delta" => return Ok(d.as_str()),
            "response.output_item.added" => self.start(i, e["item"].clone())?,
            "response.output_item.done" => self.final_item(i, &e["item"])?,
            "response.completed" => {
                if let Some(output) = e["response"]["output"].as_array() {
                    for (index, item) in output.iter().enumerate() {
                        self.final_item(index as u64, item)?;
                    }
                }
            }
            "response.function_call_arguments.done" => {
                self.final_args(
                    i,
                    e["arguments"]
                        .as_str()
                        .ok_or("Missing final tool arguments.")?,
                )?;
            }
            "content_block_start" => {
                let block = &e["content_block"];
                self.start(i, block.clone())?;
                return Ok(block["text"].as_str());
            }
            "contentBlockStart" => self.start(i, e["start"].clone())?,
            "contentBlockDelta" | "content_block_delta" => {
                if let Some(text) = d["text"].as_str() {
                    let block = self.blocks.entry(i).or_insert_with(|| json!({}));
                    append(&mut block["text"], text);
                    return Ok(Some(text));
                }
                if let Some(r) = d.get("reasoningContent") {
                    let block = self.blocks.entry(i).or_insert_with(|| json!({}));
                    for key in ["text", "signature"] {
                        if let Some(piece) = r[key].as_str() {
                            append(&mut block["reasoningContent"]["reasoningText"][key], piece);
                        }
                    }
                    if let Some(data) = r["redactedContent"].as_str() {
                        append(&mut block["reasoningContent"]["redactedContent"], data);
                    }
                }
                for key in ["thinking", "signature"] {
                    if let Some(piece) = d[key].as_str() {
                        let block = self.blocks.get_mut(&i).ok_or("Missing thinking block.")?;
                        append(&mut block[key], piece);
                    }
                }
            }
            _ => {}
        }
        let piece = match kind {
            "response.function_call_arguments.delta" => Some(d),
            "contentBlockDelta" => d.pointer("/toolUse/input"),
            "content_block_delta" => d.get("partial_json"),
            _ => None,
        };
        if let Some(piece) = piece {
            let text = piece.as_str().ok_or("Invalid tool argument fragment.")?;
            self.fragments.entry(i).or_default().push_str(text);
        }
        Ok(None)
    }

    pub fn finish(mut self) -> Result<Vec<Value>, String> {
        for (i, args) in self.fragments {
            let block = self.blocks.get_mut(&i).ok_or("Missing tool start.")?;
            if block["type"] == "function_call" {
                block["arguments"] = json!(args);
            } else {
                let call = if block["type"] == "tool_use" {
                    block
                } else {
                    block
                        .get_mut("toolUse")
                        .ok_or("Arguments outside tool block.")?
                };
                call["input"] =
                    serde_json::from_str(&args).map_err(|_| "Invalid Bedrock tool arguments.")?;
            }
        }
        Ok(self.blocks.into_values().collect())
    }
}
