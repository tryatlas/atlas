//! **Atlas endpoints** — which server a session belongs to, and every address
//! that follows from it.
//!
//! An account lives on Atlas Cloud or on a server somebody runs themselves
//! (`docs/client-contract.md` in `tryatlas/community`). Atlas Cloud is several hosts, a
//! self-hosted server is one, and nothing outside this crate builds an address
//! for either: a client asks for the [`Endpoints`] of the credential it is
//! about to send.
//!
//! # The rule this crate exists for
//!
//! **A credential goes only to the server that issued it.** An [`Access`] is
//! an access token *with* the addresses it may be sent to, minted together and
//! handed over together. A client that kept a base URL of its own and asked
//! for "the token" would send one server's token to another the moment the
//! account changes. There is no fallback either: a self-hosted address that
//! cannot be used is an [`AddressError`], never Atlas Cloud.

mod address;
mod endpoints;
mod server;

pub use address::{
    host_label, is_loopback_origin, is_private_origin, is_unencrypted_origin, is_usable_origin,
    parse_address, AddressError,
};
pub use endpoints::{ws_scheme, Endpoints};
pub use server::{feature, is_on, Features, Server};

use std::sync::Arc;

/// An access token and the addresses it may be sent to.
#[derive(Clone)]
pub struct Access {
    pub endpoints: Arc<Endpoints>,
    pub token: String,
}

impl Access {
    pub fn new(endpoints: Arc<Endpoints>, token: impl Into<String>) -> Self {
        Self {
            endpoints,
            token: token.into(),
        }
    }
}

impl std::fmt::Debug for Access {
    /// By hand: a derived one would put the token into any log line that
    /// formatted a struct holding an `Access`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access")
            .field("endpoints", &self.endpoints)
            .field("token", &"<redacted>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_access_never_prints_its_token() {
        let access = Access::new(Arc::new(Endpoints::at("http://localhost:1")), "secret-jwt");
        assert!(!format!("{access:?}").contains("secret-jwt"));
    }
}
