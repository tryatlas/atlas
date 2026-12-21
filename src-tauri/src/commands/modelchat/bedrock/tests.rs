use super::{reply, request::Endpoint};
use serde_json::{json, Value};

const RUNTIME: &str = "https://bedrock-runtime.us-east-1.amazonaws.com/openai/v1";
const MANTLE: &str = "https://bedrock-mantle.us-east-1.api.aws/v1";

#[test]
fn mantle_hosted_gpt_uses_its_model_path() {
    let ep = Endpoint::parse(MANTLE).unwrap();
    for (model, path) in [
        ("chat/openai.gpt-5.4", "/openai/v1/chat/completions"),
        ("responses/openai.gpt-6.2-astra", "/openai/v1/responses"),
        ("chat/openai.gpt-oss-20b", "/v1/chat/completions"),
    ] {
        for stream in [false, true] {
            let req = ep
                .prepare(json!({"model": model, "stream": stream}))
                .unwrap();
            assert_eq!(
                req.url,
                format!("https://bedrock-mantle.us-east-1.api.aws{path}")
            );
        }
    }
}

#[test]
fn restrict_destinations_and_preserve_profile_arns() {
    for bad in [
        "https://bedrock-runtime.us-east-1.example.com/openai/v1",
        "https://bedrock-mantle.us-east-1.api.aws.evil.test/v1",
        "https://bedrock-runtime.foo@evil.aws.amazon.com/openai/v1",
        "http://bedrock-mantle.us-east-1.api.aws/v1",
    ] {
        assert!(Endpoint::parse(bad).is_none());
    }
    let body = json!({"model":"converse/arn:aws:bedrock:us-east-1:123456789012:inference-profile/example:0"});
    let wire = Endpoint::parse(RUNTIME)
        .unwrap()
        .prepare(body.clone())
        .unwrap();
    assert!(wire
        .url
        .ends_with("inference-profile%2Fexample%3A0/converse"));
    assert!(Endpoint::parse(MANTLE).unwrap().prepare(body).is_err());
}

#[test]
fn all_endpoints_preserve_tools_pictures_and_history() {
    for (host, api, path) in [
        (RUNTIME, "invoke", "/invoke-with-response-stream"),
        (RUNTIME, "converse", "/converse-stream"),
        (RUNTIME, "messages", "/anthropic/v1/messages"),
        (RUNTIME, "chat", "/openai/v1/chat/completions"),
        (RUNTIME, "responses", "/openai/v1/responses"),
        (MANTLE, "messages", "/anthropic/v1/messages"),
        (MANTLE, "chat", "/v1/chat/completions"),
        (MANTLE, "responses", "/v1/responses"),
    ] {
        let input = json!({
            "model":format!("{api}/us.anthropic.claude-haiku-4-5-20251001-v1:0"),"stream":true,
            "tools":[{"type":"function","function":{"name":"locate","description":"find","parameters":{"type":"object"}}}],
            "messages":[
                {"role":"system","content":"task"},
                {"role":"user","content":[{"type":"text","text":"question"},{"type":"image_url","image_url":{"url":"data:image/png;base64,YWJj"}}]},
                {"role":"assistant","tool_calls":[{"id":"call-1","function":{"name":"locate","arguments":"{\"city\":\"Paris\"}"}}]},
                {"role":"tool","tool_call_id":"call-1","content":"result"}
            ]
        });
        let req = Endpoint::parse(host).unwrap().prepare(input).unwrap();
        assert!(req.url.ends_with(path));
        let body = req.body.to_string();
        for part in [
            "task", "question", "YWJj", "locate", "call-1", "Paris", "result",
        ] {
            assert!(body.contains(part), "{api} missing {part}");
        }
        if api == "responses" {
            assert_eq!(req.body["store"], false);
        }
    }
}

#[test]
fn responses_tool_output_round_trip_and_truncated_stream() {
    let wire = Endpoint::parse(RUNTIME)
        .unwrap()
        .prepare(json!({"model":"responses/us.openai.gpt-5.4"}))
        .unwrap();
    let output = json!({"status":"completed","output":[
        {"type":"function_call","name":"locate","call_id":"c1","arguments":"{\"city\":\"Paris\"}"}
    ],"usage":{"input_tokens":4,"output_tokens":3}});
    let translated = reply::completion(&wire, output.to_string().as_bytes()).unwrap();
    let v: Value = serde_json::from_slice(&translated).unwrap();
    assert_eq!(v["choices"][0]["message"]["tool_calls"][0]["id"], "c1");
    assert_eq!(v["usage"]["total_tokens"], 7);
    let mut stream = reply::Stream::new(&wire);
    let mut result = Vec::new();
    for byte in "data: {\"type\":\"response.output_text.delta\",\"delta\":\"你好\"}\n\n".bytes() {
        result.extend(stream.feed(&[byte]).unwrap());
    }
    assert!(String::from_utf8(result).unwrap().contains("你好"));
    assert!(stream.end().is_err());
}

#[test]
fn runtime_reasoning_tags_cross_stream_boundaries() {
    let wire = Endpoint::parse(RUNTIME)
        .unwrap()
        .prepare(json!({"model":"chat/openai.gpt-oss-20b-1:0","stream":true}))
        .unwrap();
    let mut stream = reply::Stream::new(&wire);
    let mut result = Vec::new();
    for piece in [
        "<rea",
        "soning>fixture</reas",
        "oning>",
        " \n<rea",
        "soning>second fixture</reasoning>answer",
        " continues",
    ] {
        let e = json!({"choices":[{"delta":{"content":piece}}]});
        result.extend(stream.feed(format!("data: {e}\n\n").as_bytes()).unwrap());
    }
    stream
        .feed(
            b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        )
        .unwrap();
    result.extend(stream.end().unwrap());
    let body = String::from_utf8(result).unwrap();
    assert!(body.contains("answer") && body.contains(" continues"));
    assert!(!body.contains("fixture") && !body.contains("reasoning>"));
}

#[test]
fn runtime_completion_removes_only_leading_reasoning_blocks() {
    let wire = Endpoint::parse(RUNTIME)
        .unwrap()
        .prepare(json!({"model":"chat/openai.gpt-oss-20b-1:0"}))
        .unwrap();
    let answer = "Use the <reasoning> tag in the example.";
    let content = format!("<reasoning>first</reasoning><reasoning>second</reasoning> {answer}");
    let raw = json!({"choices":[{"message":{"content":content},"finish_reason":"stop"}]});
    let output = reply::completion(&wire, raw.to_string().as_bytes()).unwrap();
    let v: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], answer);
}
use super::{model, route};
use futures::StreamExt;
use rig_core::message::Message;
use rig_core::streaming::{Item, StreamEvent};

#[test]
fn bedrock_prefixes_select_one_route() {
    assert_eq!(
        route("us-west-2", "responses/us.openai.gpt-5.4").unwrap().1,
        "responses/us.openai.gpt-5.4"
    );
    assert_eq!(
        route("us-east-1", "mantle/messages/anthropic.claude-haiku-4-5").unwrap(),
        (MANTLE.into(), "messages/anthropic.claude-haiku-4-5")
    );
    assert!(route("us-east-1", "mantle-openai/responses/m")
        .unwrap()
        .0
        .ends_with("/openai/v1"));
    assert!(route("BAD.region", "m").is_err());
    assert!(route("us-east-1", "mantle/").is_err());
}

#[tokio::test]
#[ignore = "one billable Bedrock request through the Model Chat transport"]
async fn live_bedrock_stream() {
    let id = std::env::var("ATLAS_BEDROCK_TEST_MODEL").unwrap();
    let key = std::env::var("AWS_BEARER_TOKEN_BEDROCK").ok();
    let chat = model(&id, key).await.unwrap();
    if std::env::var("BEDROCK_TEST_MODE").as_deref() == Ok("tool") {
        use rig_core::completion::CompletionRequest;
        let mut request =
            CompletionRequest::new(Message::user("Use the locate tool with city Paris now."));
        let definition = serde_json::from_value(json!({
            "name":"locate","description":"Locate a city",
            "parameters":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}
        })).unwrap();
        request.tools.push(std::sync::Arc::new(definition));
        request.max_tokens = Some(512);
        let mut stream = chat.stream(request).unwrap();
        let mut args = String::new();
        let mut names = Vec::new();
        while let Some(chunk) = stream.next().await {
            match chunk.unwrap() {
                Item::Event(StreamEvent::Start {
                    name: Some(name), ..
                }) => names.push(name.to_string()),
                Item::Event(StreamEvent::Arguments { json, .. }) => args.push_str(&json),
                _ => {}
            }
        }
        stream.finish().await.unwrap();
        assert_eq!(names, ["locate"]);
        assert_eq!(
            serde_json::from_str::<Value>(&args).unwrap()["city"],
            "Paris"
        );
        return;
    }
    let image = std::env::var("BEDROCK_TEST_MODE").as_deref() == Ok("image");
    let prompt = if image {
        let messages=[super::super::ChatMsg {
            role:"user".into(),content:"What color is shown? Reply in one word.".into(),
            images:vec![super::super::ImageData { mime:"image/png".into(),data:"iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAIAAADYYG7QAAAAQUlEQVR4nO3OQQ0AMBAEofNvupWx8yBBAHf3YvYDISEhoZj9QEhISChmPxASEhKK2Q+EhISEYvYDISEhoZj9oB368AX3eWaj93YAAAAASUVORK5CYII=".into() }]
        }];
        super::super::split_messages(&messages).unwrap().0
    } else {
        Message::user("Reply only OK.")
    };
    let mut stream = super::super::start_stream(&chat, prompt, vec![]).unwrap();
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        if let Item::Event(StreamEvent::Text { text, .. }) = chunk.unwrap() {
            output.push_str(&text);
        }
    }
    stream.finish().await.unwrap();
    let expected = if image { "blue" } else { "ok" };
    assert!(output.to_lowercase().contains(expected));
    assert!(!output.contains("<reasoning>"));
}
