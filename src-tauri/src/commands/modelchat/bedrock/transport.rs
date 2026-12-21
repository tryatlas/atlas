use anyhow::{anyhow, bail, Result};
use futures::StreamExt;
use reqwest::{Client, Response};
use serde_json::Value;

use super::{reply, request::Endpoint};

/// Prepare the exact request handed to reqwest after model selection.
pub(super) async fn build(
    http: &Client,
    base: &str,
    key: Option<&str>,
    chat: Value,
    history: &super::replay::History,
) -> Result<(reqwest::Request, super::request::Request)> {
    let endpoint =
        Endpoint::parse(base).ok_or_else(|| anyhow!("Expected a regional Bedrock address"))?;
    let wire = endpoint
        .prepare_with(chat, history)
        .map_err(anyhow::Error::msg)?;
    let body = wire.body.to_string();
    let request = {
        let headers = endpoint
            .headers(wire.api, &wire.url, Some(&body), key)
            .await
            .map_err(anyhow::Error::msg)?;
        let mut request = http.post(&wire.url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        request.body(body).build()?
    };
    Ok((request, wire))
}

pub(super) async fn post(
    http: &Client,
    base: &str,
    key: Option<&str>,
    chat: Value,
    history: &super::replay::History,
) -> Result<(Response, super::request::Request)> {
    let (request, wire) = build(http, base, key, chat, history).await?;
    let response = http.execute(request).await?;
    if !response.status().is_success() {
        let status = response.status();
        bail!(
            "Bedrock returned {status}: {}",
            response.text().await?.chars().take(500).collect::<String>()
        );
    }
    Ok((response, wire))
}

// Feed the translated bytes straight to Rig so a decoder error retains its
// message instead of being wrapped as a generic reqwest body error.
pub(super) fn streaming(response: Response, wire: &super::request::Request) -> super::BoxedStream {
    let initial = (response.bytes_stream(), Some(reply::Stream::new(wire)));
    let events = futures::stream::try_unfold(initial, |(mut source, state)| async move {
        let Some(mut decoder) = state else {
            return Ok::<_, anyhow::Error>(None);
        };
        while let Some(chunk) = source.next().await {
            let events = decoder.feed(&chunk?).map_err(anyhow::Error::msg)?;
            if !events.is_empty() {
                return Ok(Some((events, (source, Some(decoder)))));
            }
        }
        let end = decoder.end().map_err(anyhow::Error::msg)?;
        Ok(Some((end, (source, None))))
    });
    Box::pin(events.map(|item| item.map(super::Bytes::from).map_err(super::failure)))
}
