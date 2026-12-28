//! Every address, from the one server.

use crate::address::is_loopback_origin;
use crate::Server;

/// The base address of every service a client calls, with no trailing slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// The server these belong to, as [`Server::url`] names it.
    pub server: Option<String>,
    pub auth: String,
    /// Sync, blobs, projects, the timeline, comments, the inbox, shares,
    /// remote control (`/rc`) and their sockets.
    pub ingest: String,
    /// Pages a browser opens.
    pub web: String,
    /// Team chat, calls and Spaces.
    pub chat: String,
    /// The Organisation's agent.
    pub agent: String,
}

/// One Atlas Cloud address: the variable that overrides it, the build-time
/// value, and the deployed one.
struct Rung {
    env: &'static str,
    build: Option<&'static str>,
    default: &'static str,
}

const AUTH: Rung = Rung {
    env: "ATLAS_AUTH_URL",
    build: option_env!("ATLAS_AUTH_URL"),
    default: "https://auth.tryatlas.cc/api/auth",
};
const INGEST: Rung = Rung {
    env: "ATLAS_INGEST_URL",
    build: option_env!("ATLAS_INGEST_URL"),
    default: "https://ingest.tryatlas.cc",
};
const WEB: Rung = Rung {
    env: "ATLAS_WEB_URL",
    build: option_env!("ATLAS_WEB_URL"),
    default: "https://app.tryatlas.cc",
};
const CHAT: Rung = Rung {
    env: "ATLAS_CHAT_URL",
    build: option_env!("ATLAS_CHAT_URL"),
    default: "https://chat.tryatlas.cc",
};
/// Behind the web's proxy: the agent has no public host of its own.
const AGENT: Rung = Rung {
    env: "ATLAS_AGENT_URL",
    build: option_env!("ATLAS_AGENT_URL"),
    default: "https://app.tryatlas.cc/api/agent",
};

impl Rung {
    fn resolve(&self) -> String {
        resolve(
            std::env::var(self.env).ok().as_deref(),
            self.build,
            self.default,
            cfg!(debug_assertions),
        )
    }
}

/// The environment, then the build-time value, then the deployed address, with
/// the environment already read so a test never touches the process's.
///
/// There is deliberately no file on this ladder: one that moved Atlas Cloud's
/// address would move the next sign-in with it. A self-hosted address is
/// stored only inside a credential, by a person's own sign-in.
///
/// A release build takes a plaintext override only for a loopback host, since
/// every credential rides on these addresses. A debug build is permissive: a
/// developer may well run the services on another machine.
fn resolve(env: Option<&str>, build: Option<&str>, default: &str, permissive: bool) -> String {
    let given = |v: &&str| !v.trim().is_empty();
    let base = env
        .filter(given)
        .or(build.filter(given))
        .unwrap_or(default)
        .trim()
        .trim_end_matches('/');
    let plaintext = base.starts_with("http://") || base.starts_with("ws://");
    if plaintext && !permissive && !is_loopback_origin(base) {
        tracing::error!(
            target: "atlas_endpoints",
            %base,
            "a plaintext base is accepted only for a loopback host; using the default"
        );
        return default.to_string();
    }
    base.to_string()
}

impl Endpoints {
    pub fn of(server: &Server) -> Self {
        match server {
            Server::Cloud => Self::cloud(),
            Server::SelfHosted { url, .. } => Self::at(url),
        }
    }

    /// Atlas Cloud, read afresh each time: the overrides are the environment's.
    pub fn cloud() -> Self {
        Self {
            server: None,
            auth: AUTH.resolve(),
            ingest: INGEST.resolve(),
            web: WEB.resolve(),
            chat: CHAT.resolve(),
            agent: AGENT.resolve(),
        }
    }

    /// A self-hosted server's, all under its one origin. No override touches
    /// these: a session that names its server means that server.
    pub fn at(origin: &str) -> Self {
        let origin = origin.trim_end_matches('/');
        Self {
            server: Some(origin.to_string()),
            auth: format!("{origin}/api/auth"),
            ingest: format!("{origin}/ingest"),
            web: origin.to_string(),
            chat: format!("{origin}/chat"),
            agent: format!("{origin}/api/agent"),
        }
    }

    /// Every service at one bare base, as a stub server in a test answers.
    #[doc(hidden)]
    pub fn stub(base: &str) -> Self {
        let base = base.trim_end_matches('/').to_string();
        Self {
            server: None,
            auth: base.clone(),
            ingest: base.clone(),
            web: base.clone(),
            chat: base.clone(),
            agent: base,
        }
    }

    /// The web app's page for one Session, which needs all three ids: missing
    /// any of them it opens an empty timeline rather than an error.
    pub fn session_url(&self, org_id: &str, project_id: &str, session_id: &str) -> String {
        format!(
            "{}/timeline?org={org_id}&workspace={project_id}&session={session_id}",
            self.web
        )
    }

    /// What a guest opens. The slug is the credential, so nothing else is in it.
    pub fn share_url(&self, slug: &str) -> String {
        format!("{}/s/{slug}", self.web)
    }
}

/// `base` with its scheme rewritten for a WebSocket dial.
pub fn ws_scheme(base: &str) -> String {
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_self_hosted_server_answers_everything_at_one_origin() {
        let at = Endpoints::at("http://localhost:8000/");
        assert_eq!(at.server.as_deref(), Some("http://localhost:8000"));
        assert_eq!(at.auth, "http://localhost:8000/api/auth");
        assert_eq!(at.ingest, "http://localhost:8000/ingest");
        assert_eq!(at.web, "http://localhost:8000");
        assert_eq!(at.chat, "http://localhost:8000/chat");
        assert_eq!(at.agent, "http://localhost:8000/api/agent");
    }

    #[test]
    fn an_override_wins_and_a_blank_one_does_not() {
        let build = Some("https://staging.example/x");
        let default = "https://deployed.example";
        assert_eq!(
            resolve(Some(" http://localhost:8787/ "), build, default, false),
            "http://localhost:8787"
        );
        assert_eq!(
            resolve(Some("  "), build, default, false),
            "https://staging.example/x"
        );
        assert_eq!(resolve(None, None, default, false), default);
    }

    #[test]
    fn a_release_build_refuses_a_plaintext_override_to_another_computer() {
        let default = "https://deployed.example";
        for base in [
            "http://10.0.0.5:8787",
            "ws://ingest.example",
            "http://localhost.evil.example",
        ] {
            assert_eq!(resolve(Some(base), None, default, false), default, "{base}");
            assert_eq!(resolve(Some(base), None, default, true), base, "{base}");
        }
        for base in [
            "http://localhost:8787",
            "http://127.0.0.1:8787",
            "http://[::1]:8787",
        ] {
            assert_eq!(resolve(Some(base), None, default, false), base, "{base}");
        }
    }

    #[test]
    fn a_socket_keeps_its_transports_security() {
        assert_eq!(ws_scheme("https://a.example/chat"), "wss://a.example/chat");
        assert_eq!(ws_scheme("http://localhost:1"), "ws://localhost:1");
        assert_eq!(ws_scheme("ws://localhost:1"), "ws://localhost:1");
    }

    #[test]
    fn a_session_link_carries_all_three_ids() {
        assert_eq!(
            Endpoints::at("https://a.example").session_url("o", "w", "s"),
            "https://a.example/timeline?org=o&workspace=w&session=s"
        );
        assert_eq!(
            Endpoints::at("https://a.example").share_url("x"),
            "https://a.example/s/x"
        );
    }
}
