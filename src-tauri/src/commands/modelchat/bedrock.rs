//! Keep Rig's normal chat history and tools. Convert requests and replies at
//! the HTTP boundary, before authentication and before Rig parses the stream.
mod replay;
mod reply;
mod request;
mod sign;
mod stream_parts;
mod transport;

use super::byok;
use rig_core::http_client::{
    self, BoxedStream, Bytes, Error, HttpClientExt, LazyBody, MultipartForm, Request, Response,
    StreamingResponse,
};
use rig_core::operation::Completion;
use rig_core::providers::openai::OpenAIConfig;
use rig_core::DynModel;
use serde_json::{json, Value};
use std::future::Future;

fn route<'a>(region: &str, model: &'a str) -> Result<(String, &'a str), String> {
    let (base, id) = if let Some(id) = model.strip_prefix("mantle/") {
        (format!("https://bedrock-mantle.{region}.api.aws/v1"), id)
    } else if let Some(id) = model.strip_prefix("mantle-openai/") {
        (
            format!("https://bedrock-mantle.{region}.api.aws/openai/v1"),
            id,
        )
    } else {
        (
            format!("https://bedrock-runtime.{region}.amazonaws.com/openai/v1"),
            model,
        )
    };
    if request::Endpoint::parse(&base).is_none() || id.trim().is_empty() {
        return Err("Choose a valid AWS region and Bedrock model ID".into());
    }
    Ok((base, id))
}

pub(super) async fn model(
    model: &str,
    key: Option<String>,
) -> Result<DynModel<Completion>, String> {
    let region = byok::bedrock_option("AWS_REGION")
        .or_else(|| byok::bedrock_option("AWS_DEFAULT_REGION"))
        .unwrap_or_else(|| "us-east-1".into());
    let (base, id) = route(&region, model)?;
    let key = key.filter(|k| !k.trim().is_empty());
    if key.is_none() && !byok::bedrock_iam_enabled() {
        return Err("Set a Bedrock API key or enable ATLAS_BEDROCK_USE_AWS_CREDENTIALS".into());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let config = OpenAIConfig::new("").with_base_url(base.clone());
    let stream = byok::bedrock_option("ATLAS_BEDROCK_STREAM").as_deref() != Some("0");
    let transport = BedrockTransport {
        client,
        base,
        key,
        stream,
        history: replay::History::default(),
    };
    Ok(config.connect(transport).chat(id).into())
}

#[derive(Clone)]
struct BedrockTransport {
    history: replay::History,
    client: reqwest::Client,
    base: String,
    key: Option<String>,
    stream: bool,
}

fn failure(error: impl std::fmt::Display) -> Error {
    Error::instance(std::io::Error::other(error.to_string()))
}

impl BedrockTransport {
    async fn send_chat(
        &self,
        request: Request<Bytes>,
        stream: bool,
    ) -> http_client::Result<(reqwest::Response, request::Request)> {
        if request.uri().to_string() != format!("{}/chat/completions", self.base) {
            return Err(failure("Unexpected Bedrock destination"));
        }
        let mut chat: Value = serde_json::from_slice(request.body()).map_err(failure)?;
        chat["stream"] = json!(stream);
        if !stream {
            if let Some(fields) = chat.as_object_mut() {
                fields.remove("stream_options");
            }
        }
        transport::post(
            &self.client,
            &self.base,
            self.key.as_deref(),
            chat,
            &self.history,
        )
        .await
        .map_err(failure)
    }
}

impl HttpClientExt for BedrockTransport {
    fn send<T: Into<Bytes> + Send, U: From<Bytes> + Send + 'static>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static {
        let this = self.clone();
        let request = request.map(Into::into);
        async move {
            let (response, wire) = this.send_chat(request, false).await?;
            let body: LazyBody<U> = Box::pin(async move {
                let bytes = response.bytes().await.map_err(failure)?;
                reply::completion(&wire, &bytes)
                    .map(Bytes::from)
                    .map(U::from)
                    .map_err(failure)
            });
            Ok(Response::new(body))
        }
    }

    fn send_multipart<U: From<Bytes> + Send + 'static>(
        &self,
        _: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static {
        std::future::ready(Err(failure("Bedrock accepts JSON chat requests")))
    }

    async fn send_streaming<T: Into<Bytes> + Send>(
        &self,
        request: Request<T>,
    ) -> http_client::Result<StreamingResponse> {
        let (response, wire) = self.send_chat(request.map(Into::into), self.stream).await?;
        let stream: BoxedStream = if wire.stream {
            transport::streaming(response, &wire)
        } else {
            // Model Chat always consumes a stream. Fold a non-streaming API
            // reply into one completed delta with its token counts.
            let bytes = response.bytes().await.map_err(failure)?;
            let body = reply::completion(&wire, &bytes).map_err(failure)?;
            let value: Value = serde_json::from_slice(&body).map_err(failure)?;
            let choice = value
                .pointer("/choices/0")
                .ok_or_else(|| failure("Missing Bedrock reply"))?;
            let mut message = choice["message"].clone();
            if let Some(calls) = message["tool_calls"].as_array_mut() {
                for (i, call) in calls.iter_mut().enumerate() {
                    call["index"] = json!(i);
                }
            }
            let chunk = json!({"id":"bedrock","object":"chat.completion.chunk","model":value["model"],"created":0,
                "choices":[{"index":0,"delta":message,"finish_reason":choice["finish_reason"]}],"usage":value["usage"]});
            let body = Bytes::from(format!("data: {chunk}\n\ndata: [DONE]\n\n"));
            Box::pin(futures::stream::once(async move { Ok(body) }))
        };
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(stream)
            .map_err(failure)
    }
}

#[cfg(test)]
mod regressions;
#[cfg(test)]
mod tests;
