//! Translate the application's Chat Completions request to one regional AWS API.
//! The routing prefix belongs to the app. Everything after it is the model ID.
use super::replay::History;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Api {
    Chat,
    Responses,
    Messages,
    Invoke,
    Converse,
}

pub(super) struct Endpoint<'a> {
    pub base: &'a str,
    pub region: &'a str,
    pub mantle: bool,
}

pub(super) struct Request {
    pub api: Api,
    pub history: History,
    pub model: String,
    pub url: String,
    pub body: Value,
    pub stream: bool,
}

const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

impl<'a> Endpoint<'a> {
    pub fn parse(base: &'a str) -> Option<Self> {
        let base = base.trim_end_matches('/');
        let (region, mantle) = if let Some(host) = base.strip_prefix("https://bedrock-runtime.") {
            (host.strip_suffix(".amazonaws.com/openai/v1")?, false)
        } else {
            let host = base.strip_prefix("https://bedrock-mantle.")?;
            (
                host.strip_suffix(".api.aws/v1")
                    .or_else(|| host.strip_suffix(".api.aws/openai/v1"))?,
                true,
            )
        };
        if region.is_empty()
            || !region
                .bytes()
                .all(|c| c == b'-' || c.is_ascii_digit() || c.is_ascii_lowercase())
        {
            return None;
        }
        Some(Self {
            base,
            region,
            mantle,
        })
    }

    pub fn service(&self) -> &'static str {
        if self.mantle {
            "bedrock-mantle"
        } else {
            "bedrock"
        }
    }

    #[cfg(test)]
    pub fn prepare(&self, chat: Value) -> Result<Request, String> {
        self.prepare_with(chat, &History::default())
    }

    pub fn prepare_with(&self, mut chat: Value, history: &History) -> Result<Request, String> {
        let name = chat["model"].as_str().unwrap_or("");
        let (api, model) = match name.split_once('/') {
            Some(("invoke", id)) => (Api::Invoke, id),
            Some(("converse", id)) => (Api::Converse, id),
            Some(("messages", id)) => (Api::Messages, id),
            Some(("responses", id)) => (Api::Responses, id),
            Some(("chat", id)) => (Api::Chat, id),
            _ if self.mantle || name.starts_with("openai.") => (Api::Chat, name),
            _ => (Api::Converse, name),
        };
        if model.is_empty()
            || model.split('/').any(|s| matches!(s, "" | "." | ".."))
            || model.contains(char::is_whitespace)
            || model.contains("://")
        {
            return Err("Enter the Bedrock model or inference profile ID.".into());
        }
        let family = family_id(model);
        let oss = family.starts_with("openai.gpt-oss-");
        if oss && !self.mantle && api == Api::Responses {
            return Err(
                "GPT-OSS supports Runtime Chat or Mantle Responses. Choose one of those routes."
                    .into(),
            );
        }
        if oss
            && list(&chat["messages"]).iter().any(|m| {
                list(&m["content"])
                    .iter()
                    .any(|c| c.get("image_url").is_some() || c["type"] == "input_image")
            })
        {
            return Err(
                "GPT-OSS only accepts text. Choose a vision model or remove the image.".into(),
            );
        }
        let nova = family.starts_with("amazon.nova-");
        if api == Api::Invoke && !nova && !family.starts_with("anthropic.claude-") {
            return Err("Invoke requires an identifiable Claude or Nova model. Use converse/ for other or opaque profiles.".into());
        }
        let model = model.to_string();
        let stream = chat["stream"].as_bool().unwrap_or(false);
        let root = if self.mantle {
            format!("https://bedrock-mantle.{}.api.aws", self.region)
        } else {
            format!("https://bedrock-runtime.{}.amazonaws.com", self.region)
        };
        // Select the inference path before signing. Resolve GPT-OSS even on the hosted GPT base.
        let openai_url = |operation: &str| {
            let hosted = model.strip_prefix("openai.gpt-").is_some_and(|family| {
                matches!(
                    family.split(['.', '-']).next(),
                    Some("5" | "6" | "daybreak")
                )
            });
            if self.mantle && oss {
                format!("{root}/v1/{operation}")
            } else if self.mantle && hosted {
                format!("{root}/openai/v1/{operation}")
            } else {
                format!("{}/{operation}", self.base)
            }
        };
        let budget = chat["max_completion_tokens"]
            .as_u64()
            .or_else(|| chat["max_tokens"].as_u64());
        let temperature = chat.get("temperature").filter(|t| !t.is_null()).cloned();
        let (url, mut body) = match api {
            Api::Chat => {
                chat["model"] = json!(model);
                if let Some(obj) = chat.as_object_mut() {
                    obj.remove("max_tokens");
                }
                if let Some(n) = budget {
                    chat["max_completion_tokens"] = json!(n);
                }
                if stream {
                    chat["stream_options"] = json!({"include_usage":true});
                }
                (openai_url("chat/completions"), chat)
            }
            Api::Responses => {
                let mut body = responses(&chat, history)?;
                body["model"] = json!(model);
                body["stream"] = json!(stream);
                // History is supplied by the application, not retained server-side.
                body["store"] = json!(false);
                if let Some(n) = budget {
                    if n < 16 {
                        return Err("Responses requires at least 16 output tokens.".into());
                    }
                    body["max_output_tokens"] = json!(n);
                }
                (openai_url("responses"), body)
            }
            Api::Messages => {
                let mut body = messages(&chat, false, history)?;
                body["model"] = json!(model);
                body["stream"] = json!(stream);
                body["max_tokens"] = json!(budget.unwrap_or(4096));
                (format!("{root}/anthropic/v1/messages"), body)
            }
            Api::Invoke | Api::Converse => {
                if self.mantle {
                    return Err("InvokeModel and Converse require Bedrock Runtime.".into());
                }
                let native = api == Api::Invoke;
                let mut body = messages(&chat, !native || nova, history)?;
                if native && !nova {
                    body["anthropic_version"] = json!("bedrock-2023-05-31");
                    body["max_tokens"] = json!(budget.unwrap_or(4096));
                } else {
                    if native {
                        body["schemaVersion"] = json!("messages-v1");
                    }
                    if let Some(n) = budget {
                        body["inferenceConfig"]["maxTokens"] = json!(n);
                    }
                    if let Some(temp) = chat.get("temperature") {
                        body["inferenceConfig"]["temperature"] = temp.clone();
                    }
                }
                let action = match (native, stream) {
                    (true, false) => "invoke",
                    (true, true) => "invoke-with-response-stream",
                    (false, false) => "converse",
                    (false, true) => "converse-stream",
                };
                let id = utf8_percent_encode(&model, PATH);
                (format!("{root}/model/{id}/{action}"), body)
            }
        };
        if matches!(api, Api::Messages | Api::Responses) || (api == Api::Invoke && !nova) {
            if let Some(t) = temperature {
                body["temperature"] = t;
            }
        }
        Ok(Request {
            history: history.clone(),
            api,
            model,
            url,
            body,
            stream,
        })
    }
}

fn family_id(model: &str) -> &str {
    let id = if model.starts_with("arn:") {
        match model.split_once('/') {
            Some((prefix, id))
                if prefix.ends_with(":inference-profile")
                    || prefix.ends_with(":foundation-model") =>
            {
                id
            }
            _ => return "",
        }
    } else {
        model
    };
    match id.split_once('.') {
        Some(("us" | "eu" | "apac" | "global" | "jp" | "au" | "ca", family)) => family,
        _ => id,
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn text_of(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        text.to_owned()
    } else {
        list(value)
            .iter()
            .filter_map(|v| v["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn blocks(content: &Value, converse: bool) -> Result<Vec<Value>, String> {
    let text_block = |s: &str| {
        if converse {
            json!({"text":s})
        } else {
            json!({"type":"text","text":s})
        }
    };
    if let Some(text) = content.as_str() {
        return Ok((!text.is_empty())
            .then(|| text_block(text))
            .into_iter()
            .collect());
    }
    list(content)
        .iter()
        .map(|part| {
            if let Some(text) = part["text"].as_str() {
                return Ok(text_block(text));
            }
            let (mime, data) = part["image_url"]["url"]
                .as_str()
                .and_then(|url| url.strip_prefix("data:"))
                .and_then(|v| v.split_once(";base64,"))
                .ok_or("Bedrock requires an inline base64 image for this API.")?;
            let format = mime
                .strip_prefix("image/")
                .ok_or("Expected an image MIME type.")?;
            Ok(if converse {
                json!({"image":{"format":format,"source":{"bytes":data}}})
            } else {
                json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}})
            })
        })
        .collect()
}

fn messages(chat: &Value, converse: bool, history: &History) -> Result<Value, String> {
    let mut system = Vec::new();
    let mut turns: Vec<Value> = Vec::new();
    for message in list(&chat["messages"]) {
        let role = message["role"].as_str().unwrap_or("");
        if matches!(role, "system" | "developer") {
            let text = text_of(&message["content"]);
            if !text.is_empty() {
                system.push(text);
            }
            continue;
        }
        if role == "assistant" {
            if let Some(parts) = history.original(message)? {
                turns.push(json!({"role":"assistant","content":parts}));
                continue;
            }
        }
        let mut content = if role == "tool" {
            let id = &message["tool_call_id"];
            let parts = blocks(&message["content"], converse)?;
            if converse
                && parts
                    .iter()
                    .all(|p| p["text"].as_str().is_some_and(|t| t.trim().is_empty()))
            {
                return Err("Converse requires a nonempty tool result.".into());
            }
            vec![if converse {
                json!({"toolResult":{"toolUseId":id, "content":parts}})
            } else {
                json!({"type":"tool_result", "tool_use_id":id, "content":parts})
            }]
        } else {
            blocks(&message["content"], converse)?
        };
        for call in list(&message["tool_calls"]) {
            let id = &call["id"];
            let name = &call["function"]["name"];
            let args = &call["function"]["arguments"];
            let input: Value = if let Some(s) = args.as_str() {
                serde_json::from_str(s).map_err(|_| "Invalid JSON in tool arguments.")?
            } else {
                args.clone()
            };
            content.push(if converse {
                json!({"toolUse":{"toolUseId":id,"name":name,"input":input}})
            } else {
                json!({"type":"tool_use","id":id,"name":name,"input":input})
            });
        }
        let role = if role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        if let Some(parts) = turns
            .last_mut()
            .filter(|last| last["role"] == role)
            .and_then(|last| last["content"].as_array_mut())
        {
            parts.extend(content);
        } else if !content.is_empty() {
            turns.push(json!({"role":role,"content":content}));
        }
    }
    let mut out = json!({"messages":turns});
    if !system.is_empty() {
        let text = system.join("\n\n");
        out["system"] = if converse {
            json!([{"text":text}])
        } else {
            json!(text)
        };
    }
    let tools: Vec<Value> = list(&chat["tools"])
        .iter()
        .map(|tool| {
            let f = &tool["function"];
            let description = f["description"].as_str().unwrap_or("");
            if converse {
                json!({"toolSpec":{"name":f["name"],"description":description,"inputSchema":{"json":f["parameters"]}}})
            } else {
                json!({"name":f["name"],"description":description,"input_schema":f["parameters"]})
            }
        })
        .collect();
    if !tools.is_empty() {
        if converse {
            out["toolConfig"] = json!({"tools":tools});
        } else {
            out["tools"] = json!(tools);
        }
        let choice = &chat["tool_choice"];
        if let Some(name) = choice["function"]["name"].as_str() {
            if converse {
                out["toolConfig"]["toolChoice"] = json!({"tool":{"name":name}});
            } else {
                out["tool_choice"] = json!({"type":"tool","name":name});
            }
        } else if choice == "required" {
            if converse {
                out["toolConfig"]["toolChoice"] = json!({"any":{}});
            } else {
                out["tool_choice"] = json!({"type":"any"});
            }
        }
    }
    Ok(out)
}

fn response_content(content: &Value) -> Result<Value, String> {
    if content.is_string() {
        return Ok(content.clone());
    }
    let parts = content.as_array().ok_or("Expected Responses content.")?;
    let mut out = Vec::new();
    for part in parts {
        if let Some(url) = part
            .pointer("/image_url/url")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("data:image/"))
        {
            out.push(json!({"type":"input_image","image_url":url}));
        } else if let Some(text) = part["text"].as_str() {
            out.push(json!({"type":"input_text","text":text}));
        } else {
            return Err("Unsupported Responses content block.".into());
        }
    }
    Ok(Value::Array(out))
}

fn responses(chat: &Value, history: &History) -> Result<Value, String> {
    let mut input = Vec::new();
    for m in list(&chat["messages"]) {
        let role = &m["role"];
        if role == "assistant" {
            if let Some(parts) = history.original(m)? {
                input.extend(parts);
                continue;
            }
        }
        if role == "tool" {
            let output = response_content(&m["content"])?;
            input.push(
                json!({"type":"function_call_output","call_id":m["tool_call_id"],"output":output}),
            );
            continue;
        }
        let content = &m["content"];
        if !content.is_null() && content != "" {
            input.push(json!({"role":role,"content":response_content(content)?}));
        }
        for call in list(&m["tool_calls"]) {
            input.push(json!({"type":"function_call","call_id":call["id"],"name":call["function"]["name"],"arguments":call["function"]["arguments"]}));
        }
    }
    let mut out = json!({"input":input});
    if !list(&chat["tools"]).is_empty() {
        out["tools"] = Value::Array(
            list(&chat["tools"])
                .iter()
                .map(|tool| {
                    let mut def = tool["function"].clone();
                    def["type"] = json!("function");
                    def["strict"] = json!(false);
                    def
                })
                .collect(),
        );
        if let Some(choice) = chat.get("tool_choice") {
            out["tool_choice"] = if let Some(name) = choice.pointer("/function/name") {
                json!({"type":"function","name":name})
            } else {
                choice.clone()
            };
        }
    }
    Ok(out)
}
