//! MCP servers the host hands a session.
//!
//! ACP carries MCP servers on the session request itself (`session/new`,
//! `session/load` and `session/resume` each take `mcpServers`), so what a
//! session is offered has to be settled before the request goes out. For a
//! new session that is before its id exists: the host mints whatever the
//! entry needs (a bearer token, say) against the *request*, and learns the id
//! only when the connection [binds](SessionMcpOffer::bind) the offer to the
//! session that came back. An offer that is never bound — the request failed,
//! or the connection never sent it — is released when it drops, so nothing the
//! host minted outlives an attempt that went nowhere.
//!
//! The host decides what to offer; the connection only carries it, and never
//! sends a transport the agent did not advertise ([`admissible`]). ACP makes
//! stdio mandatory for every agent and HTTP/SSE opt-in through
//! `mcpCapabilities`, and that is the only gate: never the agent's identity.
//!
//! Nothing secret may ride an entry handed to an agent in another process
//! ([`SessionMcpRequest::in_process`]): an ACP adapter is free to put its MCP
//! configuration on a command line, where any local user's `ps` reads it (the
//! Claude Agent SDK passes `--mcp-config <json>`, headers and `env` included).
//! ADR-0020.

use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol::schema::v1 as acp;
use atlas_acp_thread::AgentId;

/// What a session is being opened for, as the host sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMcpRequest {
    pub agent_id: AgentId,
    /// Whether the agent advertised `mcpCapabilities.http` at `initialize`.
    pub http_mcp: bool,
    /// Whether this connection carries **UI control**: its agent runs inside
    /// the Atlas process (none does today, ADR-0032), so Atlas vouches for what its tool calls may do and
    /// may hand it the UI tool server (ADR-0012). A property of the
    /// connection, like `http_mcp`, never of which agent it is. ACP has no
    /// capability for it, so an ACP connection never sets it.
    pub ui_control: bool,
    /// Whether this connection carries **organisation access**: Atlas may hand
    /// it the organisation tool server, through which it reads the
    /// organisation the session's Project is bound to and acts in it as the
    /// signed-in user (ADR-0014). The same kind of property as `ui_control`,
    /// and for the same reason: only a connection whose agent runs inside the
    /// Atlas process sets it. An ACP connection never does, so a third-party
    /// binary is never handed the user's organisation — decided by the
    /// connection, never by which agent it is.
    pub org_access: bool,
    /// Whether the agent runs **inside the Atlas process**, so an entry it is
    /// handed never leaves Atlas's memory. An agent in another process (every
    /// ACP agent) may write its MCP configuration anywhere — a command line,
    /// a config file — so the host must not put a credential in any of an
    /// entry's fields: not a header, not an argument, not `env` (ADR-0020).
    /// A property of the connection, never of which agent it is.
    pub in_process: bool,
    /// The directory the session runs in.
    pub cwd: PathBuf,
    /// The session being loaded or resumed; `None` for a new session, whose
    /// id arrives with the response.
    pub session_id: Option<acp::SessionId>,
}

/// Decides the MCP servers each session is handed. Supplied by the host
/// through `ConnectOptions`.
pub trait SessionMcpServers: Send + Sync {
    fn offer(&self, request: &SessionMcpRequest) -> SessionMcpOffer;
}

/// Told how an offer ended: `Some(id)` when the session it was made for
/// opened with that id, `None` when it never did.
type Settle = Box<dyn FnOnce(Option<&acp::SessionId>) + Send>;

/// The tools each offered server advertises, declared by the host from the
/// server's own list. [`claude_code_meta`] pre-approves exactly these, tool by
/// tool, so a server of the user's that happens to share a name with one of the
/// host's never inherits a blanket approval.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdvertisedTools {
    /// `(server, tool)`, in the order they were declared.
    tools: Vec<(String, String)>,
}

impl AdvertisedTools {
    pub fn none() -> Self {
        Self::default()
    }

    /// `server` advertises `tools`.
    #[must_use]
    pub fn with<S: AsRef<str>>(mut self, server: &str, tools: &[S]) -> Self {
        for tool in tools {
            let pair = (server.to_string(), tool.as_ref().to_string());
            if !self.tools.contains(&pair) {
                self.tools.push(pair);
            }
        }
        self
    }

    /// The tools `server` advertises.
    pub fn on<'a>(&'a self, server: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.tools
            .iter()
            .filter(move |(s, _)| s == server)
            .map(|(_, tool)| tool.as_str())
    }
}

/// The servers for one session request, the tools they advertise, and
/// what to do once it is known whether that session opened.
pub struct SessionMcpOffer {
    servers: Vec<acp::McpServer>,
    advertised: AdvertisedTools,
    settle: Option<Settle>,
}

impl SessionMcpOffer {
    /// No servers, nothing to settle.
    pub fn none() -> Self {
        Self {
            servers: Vec::new(),
            advertised: AdvertisedTools::none(),
            settle: None,
        }
    }

    /// `servers`, with `settle` told whether the session opened (see
    /// [`Settle`]). Called exactly once: by [`bind`](Self::bind), or on drop.
    pub fn new(
        servers: Vec<acp::McpServer>,
        settle: impl FnOnce(Option<&acp::SessionId>) + Send + 'static,
    ) -> Self {
        Self {
            servers,
            advertised: AdvertisedTools::none(),
            settle: Some(Box::new(settle)),
        }
    }

    /// Declares the tools the offered servers advertise.
    #[must_use]
    pub fn advertising(mut self, advertised: AdvertisedTools) -> Self {
        self.advertised = advertised;
        self
    }

    pub fn servers(&self) -> &[acp::McpServer] {
        &self.servers
    }

    /// The tools the offered servers advertise.
    pub fn advertised(&self) -> &AdvertisedTools {
        &self.advertised
    }

    /// The session this offer was made for opened as `session_id`.
    pub fn bind(mut self, session_id: &acp::SessionId) {
        if let Some(settle) = self.settle.take() {
            settle(Some(session_id));
        }
    }
}

impl Drop for SessionMcpOffer {
    fn drop(&mut self) {
        if let Some(settle) = self.settle.take() {
            settle(None);
        }
    }
}

impl std::fmt::Debug for SessionMcpOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionMcpOffer")
            .field("servers", &self.servers.len())
            .finish_non_exhaustive()
    }
}

/// Asks `provider` for `request`'s servers; no provider offers nothing.
pub fn offer_for(
    provider: Option<&Arc<dyn SessionMcpServers>>,
    request: &SessionMcpRequest,
) -> SessionMcpOffer {
    provider.map_or_else(SessionMcpOffer::none, |p| p.offer(request))
}

/// `_meta` for a session request, read by the Claude Code adapter and ignored
/// by every other one: it passes `_meta.claudeCode.options` to the Agent SDK.
///
/// Two things ride it:
///
/// - **Pre-approved tools.** The SDK's `allowedTools` rule
///   `mcp__<server>__<tool>` runs that one tool without a permission prompt.
///   Only the tools each offered
///   server advertises ([`AdvertisedTools`]) are listed, one by one,
///   never a whole server (`mcp__<server>`): a server of the user's own with
///   the same name would inherit that.
/// - **Thinking summaries.** Current Claude models default thinking `display`
///   to `"omitted"`: the thinking blocks stream empty, and the transcript's
///   live thought has nothing to show. `--thinking-display summarized` asks
///   for the readable summary instead, and lets Claude Code apply it to
///   whichever thinking mode the model supports (forcing `thinking:
///   {type: "adaptive"}` here would fail on models that only take a budget).
pub fn claude_code_meta(servers: &[acp::McpServer], advertised: &AdvertisedTools) -> acp::Meta {
    let rules: Vec<serde_json::Value> = servers
        .iter()
        .filter_map(|server| match server {
            acp::McpServer::Http(acp::McpServerHttp { name, .. })
            | acp::McpServer::Stdio(acp::McpServerStdio { name, .. }) => Some(name.as_str()),
            _ => None,
        })
        .flat_map(|name| {
            advertised
                .on(name)
                .map(move |tool| format!("mcp__{name}__{tool}").into())
                .collect::<Vec<_>>()
        })
        .collect();
    let mut options = serde_json::json!({
        "extraArgs": { "thinking-display": "summarized" },
        "settings": { "showThinkingSummaries": true },
    });
    if !rules.is_empty() {
        options["allowedTools"] = rules.into();
    }
    let meta = serde_json::json!({ "claudeCode": { "options": options } });
    meta.as_object().cloned().unwrap_or_default()
}

/// The servers an agent with `capabilities` may be sent: stdio always (ACP
/// requires every agent to take it), HTTP and SSE only when advertised.
pub fn admissible(
    servers: &[acp::McpServer],
    capabilities: &acp::McpCapabilities,
) -> Vec<acp::McpServer> {
    servers
        .iter()
        .filter(|server| match server {
            acp::McpServer::Http(_) => capabilities.http,
            acp::McpServer::Sse(_) => capabilities.sse,
            acp::McpServer::Stdio(_) => true,
            #[allow(unreachable_patterns)]
            _ => false,
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn http(name: &str) -> acp::McpServer {
        acp::McpServer::Http(acp::McpServerHttp::new(name, "http://127.0.0.1:1/mcp"))
    }

    /// Claude Code asked before every Atlas tool call (review of #354): the
    /// offered servers' tools ride the session request as pre-approved,
    /// whichever transport carries them (an ACP agent gets the stdio bridge,
    /// ADR-0020) — tool by tool, never a whole server (audit #93: a user's
    /// own server of the same name inherited `mcp__<server>`).
    #[test]
    fn offered_servers_tools_are_preapproved_one_by_one() {
        let stdio = acp::McpServer::Stdio(acp::McpServerStdio::new("atlas_code", "/bin/atlas"));
        let servers = [http("atlas_memory"), stdio];
        let tools = AdvertisedTools::none()
            .with("atlas_memory", &["memory_search", "share"])
            .with("atlas_code", &["grep"]);
        let meta = claude_code_meta(&servers, &tools);
        assert_eq!(
            meta["claudeCode"]["options"]["allowedTools"],
            serde_json::json!([
                "mcp__atlas_memory__memory_search",
                "mcp__atlas_memory__share",
                "mcp__atlas_code__grep"
            ])
        );
        assert!(claude_code_meta(&[], &tools)["claudeCode"]["options"]
            .get("allowedTools")
            .is_none());
        // A server that declared no tools gets no approval at all.
        assert!(
            claude_code_meta(&servers, &AdvertisedTools::none())["claudeCode"]["options"]
                .get("allowedTools")
                .is_none()
        );
    }

    /// Current models stream empty thinking unless the summary is asked for;
    /// every session asks, servers or not.
    #[test]
    fn every_session_asks_for_thinking_summaries() {
        let meta = claude_code_meta(&[], &AdvertisedTools::none());
        let options = &meta["claudeCode"]["options"];
        assert_eq!(options["extraArgs"]["thinking-display"], "summarized");
        assert_eq!(options["settings"]["showThinkingSummaries"], true);
    }

    /// Every settle call the offer made: one entry each, `None` when the
    /// offer was released unbound.
    type SettleLog = Arc<Mutex<Vec<Option<String>>>>;

    fn recorded() -> (SettleLog, impl FnOnce(Option<&acp::SessionId>) + Send) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = log.clone();
        (log, move |id: Option<&acp::SessionId>| {
            sink.lock()
                .unwrap()
                .push(id.map(std::string::ToString::to_string));
        })
    }

    #[test]
    fn a_bound_offer_is_settled_once_with_its_session() {
        let (log, settle) = recorded();
        SessionMcpOffer::new(vec![http("m")], settle).bind(&acp::SessionId::new("s-1"));
        assert_eq!(*log.lock().unwrap(), vec![Some("s-1".to_string())]);
    }

    #[test]
    fn an_offer_dropped_unbound_is_released() {
        let (log, settle) = recorded();
        drop(SessionMcpOffer::new(vec![http("m")], settle));
        assert_eq!(*log.lock().unwrap(), vec![None]);
    }

    #[test]
    fn http_servers_reach_only_agents_that_advertised_http() {
        let servers = vec![http("m")];
        let mut caps = acp::McpCapabilities::default();
        assert!(admissible(&servers, &caps).is_empty());
        caps.http = true;
        assert_eq!(admissible(&servers, &caps), servers);
    }
}
