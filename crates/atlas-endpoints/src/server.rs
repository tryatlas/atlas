//! Atlas Cloud, or a server somebody runs themselves.

use std::collections::BTreeMap;

/// What a self-hosted server says it has, by name. Unknown names are kept: a
/// newer server may offer something this build has never heard of.
pub type Features = BTreeMap<String, bool>;

/// The feature names this app acts on.
pub mod feature {
    pub const CHAT: &str = "chat";
    pub const CALLS: &str = "calls";
    pub const SPACES: &str = "spaces";
    pub const AGENT: &str = "agent";
    pub const REMOTE_CONTROL: &str = "remoteControl";
    pub const SHARED_THREADS: &str = "sharedThreads";
}

/// Does a self-hosted server that answered `features` have this one? A name it
/// does not mention is off.
pub fn is_on(features: &Features, feature: &str) -> bool {
    features.get(feature).copied().unwrap_or(false)
}

/// The server a session belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Server {
    /// The hosted service at tryatlas.cc.
    #[default]
    Cloud,
    /// One a person or their team runs. "Local server" to the person choosing
    /// it; never `local` in code, which names what stays on this machine.
    SelfHosted {
        /// An origin, as [`crate::parse_address`] returns it.
        url: String,
        /// The server's own answer, as last heard. Offline, used as stored.
        features: Features,
    },
}

impl Server {
    /// The server's address, or `None` for Atlas Cloud. This is what a stored
    /// record names a server by: two sessions are on the same server exactly
    /// when these are equal, whatever features each last heard of.
    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Cloud => None,
            Self::SelfHosted { url, .. } => Some(url),
        }
    }

    pub fn is_same(&self, other: &Server) -> bool {
        self.url() == other.url()
    }

    pub fn is_self_hosted(&self) -> bool {
        matches!(self, Self::SelfHosted { .. })
    }

    /// Atlas Cloud has everything (each Organisation's own flags decide the
    /// rest). A self-hosted server has what it says, and a name it does not
    /// mention is off.
    pub fn has(&self, feature: &str) -> bool {
        match self {
            Self::Cloud => true,
            Self::SelfHosted { features, .. } => is_on(features, feature),
        }
    }

    /// How a person knows it.
    pub fn label(&self) -> String {
        match self {
            Self::Cloud => "Atlas Cloud".into(),
            Self::SelfHosted { url, .. } => crate::host_label(url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosted(features: &[(&str, bool)]) -> Server {
        Server::SelfHosted {
            url: "http://localhost:8000".into(),
            features: features
                .iter()
                .map(|(name, on)| (name.to_string(), *on))
                .collect(),
        }
    }

    #[test]
    fn a_feature_a_server_does_not_mention_is_off() {
        let server = hosted(&[("sync", true), ("chat", false)]);
        assert!(server.has("sync"));
        assert!(!server.has(feature::CHAT));
        assert!(!server.has(feature::REMOTE_CONTROL));
        assert!(Server::Cloud.has(feature::REMOTE_CONTROL));
    }

    #[test]
    fn a_server_is_known_by_its_address_not_its_features() {
        assert!(hosted(&[("chat", true)]).is_same(&hosted(&[])));
        assert!(!hosted(&[]).is_same(&Server::Cloud));
    }
}
