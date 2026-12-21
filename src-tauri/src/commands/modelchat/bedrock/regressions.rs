use super::{
    reply,
    request::{Endpoint, Request},
    route,
};
use serde_json::{json, Value};

const GPT: &str = "openai.gpt-oss-20b-1:0";
const RES: &str = "responses/us.openai.gpt-5.4";
const CLAUDE: &str = "us.anthropic.claude-haiku-4-5-20251001-v1:0";
const MESSAGES: &str = "messages/us.anthropic.claude-haiku-4-5-20251001-v1:0";
const IMAGE: &str = "data:image/png;base64,YWJj";

#[tokio::test]
async fn custom_selection_reaches_the_signed_http_boundary_and_decodes() {
    use futures::StreamExt;
    let client = reqwest::Client::new();
    let history = super::replay::History::default();
    for (id, expected) in [
        ("mantle-openai/chat/openai.gpt-oss-20b","https://bedrock-mantle.us-east-1.api.aws/v1/chat/completions"),
        ("mantle/chat/openai.gpt-5.4","https://bedrock-mantle.us-east-1.api.aws/openai/v1/chat/completions"),
        ("converse/arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc123def456","https://bedrock-runtime.us-east-1.amazonaws.com/model/arn%3Aaws%3Abedrock%3Aus-east-1%3A123456789012%3Aapplication-inference-profile%2Fabc123def456/converse-stream")
    ]{
        let (base,model)=route("us-east-1",id).unwrap();
        let (request,wire)=super::transport::build(&client,&base,Some("fixture"),
            json!({"model":model,"stream":true,"messages":[{"role":"user","content":"test"}]}),&history).await.unwrap();
        assert_eq!(request.method(),"POST");
        assert_eq!(request.url().as_str(),expected);
        assert_eq!(request.headers()["authorization"],"Bearer fixture");
        let body:Value=serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body,wire.body);
        if id.starts_with("mantle"){
            assert_eq!(body["model"],wire.model);
            let chunk=json!({"choices":[{"delta":{"content":"answer"},"finish_reason":"stop"}]});
            let response=http::Response::new(format!("data: {chunk}\n\ndata: [DONE]\n\n")).into();
            let mut stream=super::transport::streaming(response,&wire);
            let first=stream.next().await.unwrap().unwrap();
            assert!(std::str::from_utf8(&first).unwrap().contains("answer"));
            let last=stream.next().await.unwrap().unwrap();
            assert!(last.ends_with(b"[DONE]\n\n"));
        }
    }
}

#[test]
fn mantle_usage_can_terminate_a_finished_chat_only() {
    let req = prepare("mantle/openai.gpt-oss-20b", json!({})).unwrap();
    let usage =
        json!({"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":3,"total_tokens":8}});
    let choice = json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]});
    assert!(events(&req, std::slice::from_ref(&usage)).is_err());
    let pair = [choice, usage];
    assert!(events(&req, &pair).unwrap().contains("\"total_tokens\":8"));
    assert!(events(&prepare(GPT, json!({})).unwrap(), &pair).is_err());
}

fn prepare(id: &str, mut v: Value) -> Result<Request, String> {
    let (base, model) = route("us-east-1", id)?;
    v["model"] = json!(model);
    Endpoint::parse(&base).unwrap().prepare(v)
}

fn decoded(req: &Request, raw: Value) -> Result<Value, String> {
    let bytes = reply::completion(req, raw.to_string().as_bytes())?;
    Ok(serde_json::from_slice(&bytes).unwrap())
}
fn stream(req: &Request, raw: &str) -> Result<String, String> {
    let mut decoder = reply::Stream::new(req);
    let mut out = vec![];
    for bytes in raw.as_bytes().chunks(3) {
        out.extend(decoder.feed(bytes)?);
    }
    out.extend(decoder.end()?);
    Ok(String::from_utf8(out).unwrap())
}
fn events(req: &Request, items: &[Value]) -> Result<String, String> {
    stream(
        req,
        &items
            .iter()
            .map(|item| format!("data: {item}\n\n"))
            .collect::<String>(),
    )
}

#[test]
fn mantle_path_follows_model_in_both_directions() {
    for prefix in ["mantle", "mantle-openai"] {
        for (api, path) in [("chat", "chat/completions"), ("responses", "responses")] {
            for stream in [false, true] {
                for (id, base) in [
                    ("openai.gpt-5.4", "openai/v1"),
                    ("openai.gpt-oss-20b", "v1"),
                    ("openai.gpt-5.4", "openai/v1"),
                ] {
                    let wire =
                        prepare(&format!("{prefix}/{api}/{id}"), json!({"stream":stream})).unwrap();
                    assert_eq!(
                        wire.url,
                        format!("https://bedrock-mantle.us-east-1.api.aws/{base}/{path}")
                    );
                    assert_eq!(wire.body["model"], id);
                }
            }
        }
    }
}
#[test]
fn invoke_uses_the_backing_family_and_encodes_the_arn_once() {
    let arn = "arn:aws:bedrock:us-east-1:123456789012:inference-profile";
    for id in [
        "us.meta.llama3-2-3b-instruct-v1:0",
        "opaque",
        "us.fake.anthropic.claude",
    ] {
        assert!(prepare(&format!("invoke/{arn}/{id}"), json!({})).is_err());
    }
    for id in [CLAUDE, "us.amazon.nova-lite-v1:0"] {
        let wire = prepare(&format!("invoke/{arn}/{id}"), json!({})).unwrap();
        assert_eq!(wire.body["anthropic_version"].is_string(), id == CLAUDE);
        assert!(wire.url.contains("inference-profile%2Fus."));
        assert!(wire.url.ends_with("%3A0/invoke"));
    }
    let opaque =
        "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc123def456";
    assert!(prepare(&format!("invoke/{opaque}"), json!({})).is_err());
    assert_eq!(
        prepare(&format!("converse/{opaque}"), json!({}))
            .unwrap()
            .model,
        opaque
    );
}
#[test]
fn reject_unsupported_gpt_oss_requests() {
    for stream in [false, true] {
        assert!(prepare(&format!("responses/{GPT}"), json!({"stream":stream})).is_err());
        let body = json!({"stream":stream,"messages":[{"role":"user","content":[{"image_url":{"url":IMAGE}}]}]});
        for id in [
            GPT,
            "converse/openai.gpt-oss-120b-1:0",
            "mantle/openai.gpt-oss-20b",
            "mantle/responses/openai.gpt-oss-120b",
        ] {
            assert!(prepare(id, body.clone()).is_err(), "{id}");
        }
        assert!(prepare(RES, body).is_ok());
    }
}
#[test]
fn respect_explicit_controls() {
    for id in [RES, "mantle/responses/openai.gpt-oss-20b"] {
        for field in ["max_tokens", "max_completion_tokens"] {
            assert!(prepare(id, json!({(field):8})).is_err());
            for limit in [16, 27] {
                assert_eq!(
                    prepare(id, json!({(field):limit})).unwrap().body["max_output_tokens"],
                    limit
                );
            }
        }
    }
    for id in [
        MESSAGES,
        "invoke/us.anthropic.claude-haiku-4-5-20251001-v1:0",
        "mantle/responses/openai.gpt-oss-20b",
    ] {
        assert_eq!(
            prepare(id, json!({"temperature":0})).unwrap().body["temperature"],
            0
        );
        assert!(prepare(id, json!({}))
            .unwrap()
            .body
            .get("temperature")
            .is_none());
    }
}
#[test]
fn reject_missing_or_partial_terminal_records() {
    let chat = prepare(GPT, json!({})).unwrap();
    for input in [
        "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\ndata: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\ndata: {",
    ]{assert!(stream(&chat,input).is_err(),"{input}");}
    assert!(stream(&prepare(RES, json!({})).unwrap(), "data: [DONE]\n\n").is_err());
    assert!(events(
        &prepare(MESSAGES, json!({})).unwrap(),
        &[json!({"type":"message_stop"})]
    )
    .is_err());
    assert!(decoded(
        &chat,
        json!({"choices":[{"message":{"content":"partial"}}]})
    )
    .is_err());
}
#[test]
fn sse_decodes_multiline_utf8_and_bounds_unfinished_events() {
    let req = prepare(GPT, json!({})).unwrap();
    for eol in ["\n", "\r\n"] {
        let input=": comment\ndata: {\"choices\":\ndata: [{\"delta\":{\"content\":\"你好\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".replace('\n',eol);
        assert!(stream(&req, &input).unwrap().contains("你好"));
    }
    let mut decoder = reply::Stream::new(&req);
    assert!(decoder.feed(&vec![b'x'; 9 * 1024 * 1024]).is_err());
}
#[test]
fn finalize_reasoning_without_exposing_partial_output() {
    let req = prepare(GPT, json!({})).unwrap();
    for (content, stop) in [
        ("<reasoning>secret", "length"),
        ("<reasoning>secret", "stop"),
        ("partial", "length"),
        ("<rea", "stop"),
        ("<", "stop"),
    ] {
        let v = decoded(
            &req,
            json!({"choices":[{"message":{"content":content},"finish_reason":stop}]}),
        );
        let event = json!({"choices":[{"delta":{"content":content},"finish_reason":stop}]});
        let s = stream(&req, &format!("data: {event}\n\ndata: [DONE]\n\n"));
        if stop == "length" || content.contains("secret") {
            for error in [v.unwrap_err(), s.unwrap_err()] {
                assert!(!error.contains("secret"));
            }
        } else {
            assert_eq!(v.unwrap()["choices"][0]["message"]["content"], content);
            assert!(s.unwrap().contains(content));
        }
    }
}
#[test]
fn calls_require_unique_ids_real_objects_and_clean_stops() {
    let req = prepare(CLAUDE, json!({})).unwrap();
    let call = json!({"toolUse":{"toolUseId":"t","name":"locate","input":{}}});
    for reason in [
        "malformed_tool_use",
        "malformed_model_output",
        "max_tokens",
        "guardrail_intervened",
        "end_turn",
    ] {
        assert!(
            decoded(
                &req,
                json!({"output":{"message":{"content":[call]}},"stopReason":reason})
            )
            .is_err(),
            "{reason}"
        );
    }
    assert!(decoded(
        &req,
        json!({"output":{"message":{"content":[call,call]}},"stopReason":"tool_use"})
    )
    .is_err());
    let res = prepare(RES, json!({})).unwrap();
    for args in [Value::Null, json!("[]"), json!("{")] {
        assert!(decoded(&res,json!({"status":"completed","output":[{"type":"function_call","call_id":"c","name":"lookup","arguments":args}]})).is_err());
    }
}
#[test]
fn preserve_native_and_openai_usage() {
    let req = prepare(CLAUDE, json!({})).unwrap();
    let v=decoded(&req,json!({"output":{"message":{"content":[{"text":"ok"}]}},"stopReason":"end_turn","usage":{"inputTokens":10,"outputTokens":3,"cacheReadInputTokens":20,"cacheWriteInputTokens":5}})).unwrap();
    assert_eq!(v["usage"]["total_tokens"], 38);
    assert_eq!(v["usage"]["prompt_tokens"], 35);
    assert_eq!(v["usage"]["prompt_tokens_details"]["cached_tokens"], 20);
    assert_eq!(v["usage"]["prompt_tokens_details"]["cache_write_tokens"], 5);
    let v=decoded(&prepare(RES,json!({})).unwrap(),json!({"status":"completed","output":[{"type":"message","content":[{"text":"ok"}]}],"usage":{"input_tokens":10,"output_tokens":3,"input_tokens_details":{"cached_tokens":5},"output_tokens_details":{"reasoning_tokens":2}}})).unwrap();
    assert_eq!(v["usage"]["total_tokens"], 13);
    assert_eq!(v["usage"]["prompt_tokens_details"]["cached_tokens"], 5);
    assert_eq!(
        v["usage"]["completion_tokens_details"]["reasoning_tokens"],
        2
    );
}
#[test]
fn preserve_tool_result_media_and_reject_blank_converse_results() {
    let body = json!({"messages":[{"role":"tool","tool_call_id":"t","content":[{"text":"caption"},{"image_url":{"url":IMAGE}}]}]});
    let wire = prepare(RES, body).unwrap();
    let item = &wire.body["input"][0];
    assert_eq!(item["call_id"], "t");
    assert_eq!(item["output"][0]["text"], "caption");
    assert_eq!(item["output"][1]["image_url"], IMAGE);
    for blank in ["", "  "] {
        assert!(prepare(
            CLAUDE,
            json!({"messages":[{"role":"tool","tool_call_id":"t","content":blank}]})
        )
        .is_err());
    }
}

fn streamed_calls(body: &str) -> Value {
    let mut chunks = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .filter_map(|v| v.pointer("/choices/0/delta/tool_calls").cloned());
    let calls = chunks.next().unwrap();
    assert!(chunks.next().is_none());
    calls
}

#[test]
fn messages_keep_initial_input_unless_fragments_follow() {
    let req = prepare(MESSAGES, json!({})).unwrap();
    for (input, fragment, expected) in [
        (json!({}), None, json!({})),
        (json!({"city":"Paris"}), None, json!({"city":"Paris"})),
        (
            json!({}),
            Some("{\"city\":\"Lyon\"}"),
            json!({"city":"Lyon"}),
        ),
    ] {
        let mut items = vec![json!({"type":"content_block_start","index":0,
            "content_block":{"id":"t","type":"tool_use","name":"locate","input":input}})];
        if let Some(piece) = fragment {
            items.push(
                json!({"type":"content_block_delta","index":0,"delta":{"partial_json":piece}}),
            );
        }
        items.extend([
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
            json!({"type":"message_stop"}),
        ]);
        let calls = streamed_calls(&events(&req, &items).unwrap());
        assert_eq!(calls[0]["function"]["arguments"], expected.to_string());
    }
}

#[test]
fn validate_interleaved_calls_before_emitting_any_part_of_the_batch() {
    let req = prepare(GPT, json!({})).unwrap();
    for (second, tail, stop, valid) in [
        ("b", "}", "tool_calls", true),
        ("a", "}", "tool_calls", false),
        ("b", "?", "tool_calls", false),
        ("b", "}", "length", false),
    ] {
        let mut decoder = reply::Stream::new(&req);
        for delta in [
            json!({"tool_calls":[{"index":0,"id":"a","function":{"name":"first","arguments":"{"}}]}),
            json!({"tool_calls":[{"index":1,"id":second,"function":{"name":"second","arguments":"{"}}]}),
            json!({"tool_calls":[{"index":1,"function":{"arguments":tail}}]}),
            json!({"tool_calls":[{"index":0,"function":{"arguments":"}"}}]}),
        ] {
            let e = json!({"choices":[{"delta":delta}]});
            let bytes = decoder.feed(format!("data: {e}\n\n").as_bytes()).unwrap();
            assert!(!String::from_utf8(bytes).unwrap().contains("tool_calls"));
        }
        let finish = json!({"choices":[{"delta":{},"finish_reason":stop}]});
        decoder
            .feed(format!("data: {finish}\n\ndata: [DONE]\n\n").as_bytes())
            .unwrap();
        if valid {
            let calls = streamed_calls(&String::from_utf8(decoder.end().unwrap()).unwrap());
            assert_eq!(calls[0]["id"], "a");
            assert_eq!(calls[1]["id"], "b");
        } else {
            assert!(decoder.end().is_err());
        }
    }
}

fn continuation(req: &Request, model: &str, calls: Value) -> Value {
    let (base, id) = route("us-east-1", model).unwrap();
    Endpoint::parse(&base)
        .unwrap()
        .prepare_with(
            json!({"model":id,"messages":[
                {"role":"user","content":"Where?"},
                {"role":"assistant","tool_calls":calls},
                {"role":"tool","tool_call_id":"c","content":"result"}
            ]}),
            &req.history,
        )
        .unwrap()
        .body
}

#[test]
fn responses_replay_encrypted_items_and_reconcile_final_arguments_once() {
    let opaque =
        json!({"type":"reasoning","id":"r","summary":[],"encrypted_content":"opaque-marker"});
    let call = json!({"type":"function_call","id":"item","call_id":"c","name":"locate","arguments":"{\"city\":\"Paris\"}"});
    let output = json!({"status":"completed","output":[opaque,call]});
    for mode in [
        "regular",
        "delta",
        "arguments.done",
        "item.done",
        "completed",
    ] {
        let req = prepare(RES, json!({})).unwrap();
        let calls = if mode == "regular" {
            let v = decoded(&req, output.clone()).unwrap();
            assert!(!v.to_string().contains("opaque-marker"));
            v["choices"][0]["message"]["tool_calls"].clone()
        } else {
            let mut items = vec![
                json!({"type":"response.output_item.added","output_index":0,"item":opaque}),
                json!({"type":"response.output_item.added","output_index":1,
                    "item":{"type":"function_call","id":"item","call_id":"c","name":"locate","arguments":""}}),
            ];
            if mode == "delta" {
                items.push(json!({"type":"response.function_call_arguments.delta","output_index":1,"delta":call["arguments"]}));
            }
            if mode == "arguments.done" || mode == "delta" {
                items.push(json!({"type":"response.function_call_arguments.done","output_index":1,"arguments":call["arguments"]}));
            }
            if mode == "item.done" || mode == "delta" {
                items
                    .push(json!({"type":"response.output_item.done","output_index":1,"item":call}));
            }
            let final_reply = if mode == "completed" || mode == "delta" {
                output.clone()
            } else {
                json!({"status":"completed"})
            };
            items.push(json!({"type":"response.completed","response":final_reply}));
            let body = events(&req, &items).unwrap();
            assert!(!body.contains("opaque-marker"));
            streamed_calls(&body)
        };
        assert_eq!(calls[0]["function"]["arguments"], call["arguments"]);
        let body = continuation(&req, RES, calls);
        assert_eq!(body["store"], false);
        assert_eq!(body["input"][1], opaque);
        assert_eq!(body["input"][2], call);
        assert_eq!(body["input"][3]["call_id"], "c");
    }
}

#[test]
fn converse_replays_signed_blocks_in_order_only_on_the_original_client() {
    let req = prepare(CLAUDE, json!({})).unwrap();
    let parts = json!([
        {"reasoningContent":{"reasoningText":{"text":"private","signature":"signed"}}},
        {"reasoningContent":{"redactedContent":"YQ=="}},
        {"toolUse":{"toolUseId":"c","name":"locate","input":{}}}
    ]);
    let v = decoded(
        &req,
        json!({"stopReason":"tool_use","output":{"message":{"content":parts}}}),
    )
    .unwrap();
    assert!(!v.to_string().contains("private"));
    let calls = &v["choices"][0]["message"]["tool_calls"];
    let wire = continuation(&req, CLAUDE, calls.clone());
    assert_eq!(wire["messages"][1]["content"], parts);
    let other = continuation(&prepare(CLAUDE, json!({})).unwrap(), CLAUDE, calls.clone());
    assert!(!other.to_string().contains("signed"));
}

#[test]
fn streamed_converse_keeps_signature_and_usage_after_stop() {
    let req = prepare(CLAUDE, json!({})).unwrap();
    let mut decoder = reply::Stream::new(&req);
    let mut out = vec![];
    for (kind, e) in [
        (
            "contentBlockDelta",
            json!({"contentBlockIndex":0,"delta":{"reasoningContent":{"text":"private"}}}),
        ),
        (
            "contentBlockDelta",
            json!({"contentBlockIndex":0,"delta":{"reasoningContent":{"signature":"abc"}}}),
        ),
        (
            "contentBlockStart",
            json!({"contentBlockIndex":1,"start":{"toolUse":{"toolUseId":"c","name":"locate"}}}),
        ),
        (
            "contentBlockDelta",
            json!({"contentBlockIndex":1,"delta":{"toolUse":{"input":"{}"}}}),
        ),
        ("messageStop", json!({"stopReason":"tool_use"})),
        (
            "metadata",
            json!({"usage":{"inputTokens":10,"cacheReadInputTokens":20,"cacheWriteInputTokens":5,"outputTokens":3}}),
        ),
    ] {
        decoder.event(kind, &e, &mut out).unwrap();
    }
    out.extend(decoder.end().unwrap());
    let body = String::from_utf8(out).unwrap();
    assert!(!body.contains("private"));
    assert!(body.contains("\"total_tokens\":38"));
    let wire = continuation(&req, CLAUDE, streamed_calls(&body));
    assert_eq!(
        wire["messages"][1]["content"][0]["reasoningContent"]["reasoningText"],
        json!({"text":"private","signature":"abc"})
    );
}
