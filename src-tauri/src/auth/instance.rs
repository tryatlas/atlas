//! Is there an Atlas server at this address, and may a person sign in there?
//!
//! `GET {server}/api/instance`, with no credential: a server that turns out to
//! be somebody else's has been sent nothing. The table of answers is the
//! client contract's (`docs/client-contract.md` in `tryatlas/community`, A3), shared with
//! `atlas-cli` down to the wording.

use std::time::Duration;

use atlas_endpoints::{is_loopback_origin, parse_address, Features};
use serde::{Deserialize, Serialize};

const TIMEOUT: Duration = Duration::from_secs(5);

/// The newest `protocol` this build speaks.
const PROTOCOL: u64 = 1;

/// What a server says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// The address it believes it is at, as an origin when it is a usable one.
    pub url: String,
    pub needs_setup: bool,
    pub features: Features,
}

/// Why an address did not answer as an Atlas server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoInstance {
    Unreachable,
    /// It refuses this name for itself (`400`, and not JSON).
    OtherName,
    /// It redirects to `https` on the same host.
    Secure(String),
    NotAtlas,
    TooNew,
}

/// Ask `origin` what it is.
pub async fn fetch(origin: &str) -> Result<Instance, NoInstance> {
    // Its own client: a redirect here is an answer, not a step.
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(TIMEOUT)
        .build()
        .map_err(|_| NoInstance::Unreachable)?;
    let res = http
        .get(format!("{origin}/api/instance"))
        .send()
        .await
        .map_err(|_| NoInstance::Unreachable)?;

    if res.status().is_redirection() {
        let location = res
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok());
        return Err(location
            .and_then(|to| secure_twin(origin, to))
            .map_or(NoInstance::NotAtlas, NoInstance::Secure));
    }
    let status = res.status();
    let body = res.bytes().await.map_err(|_| NoInstance::Unreachable)?;
    read_answer(status.as_u16(), &body)
}

/// `to`, when it is this same host over `https`.
fn secure_twin(origin: &str, to: &str) -> Option<String> {
    let from = url::Url::parse(origin).ok()?;
    let to = from.join(to).ok()?;
    (from.scheme() == "http" && to.scheme() == "https" && from.host() == to.host())
        .then(|| to.origin().ascii_serialization())
}

fn read_answer(status: u16, body: &[u8]) -> Result<Instance, NoInstance> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        #[serde(default)]
        product: String,
        #[serde(default)]
        protocol: u64,
        #[serde(default)]
        url: String,
        #[serde(default)]
        needs_setup: bool,
        #[serde(default)]
        features: serde_json::Map<String, serde_json::Value>,
    }

    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Err(if status == 400 {
            NoInstance::OtherName
        } else {
            NoInstance::NotAtlas
        });
    };
    let answer: Answer = serde_json::from_value(json).map_err(|_| NoInstance::NotAtlas)?;
    if !(200..300).contains(&status) || answer.product != "atlas" {
        return Err(NoInstance::NotAtlas);
    }
    if answer.protocol > PROTOCOL {
        return Err(NoInstance::TooNew);
    }
    Ok(Instance {
        url: answer.url.trim_end_matches('/').to_string(),
        needs_setup: answer.needs_setup,
        features: answer
            .features
            .into_iter()
            .filter_map(|(name, on)| on.as_bool().map(|on| (name, on)))
            .collect(),
    })
}

/// What the sign-in screen does next with a typed address.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Probe {
    /// Sign in at `url`.
    Ready { url: String, features: Features },
    /// No account on it yet: nobody could approve a sign-in.
    NeedsSetup {
        url: String,
        setup_url: String,
        message: String,
    },
    /// Not here, but the person may choose to try `url` instead.
    Elsewhere { url: String, message: String },
    /// Say why, under the field.
    Refused { message: String },
}

/// A typed address, all the way to an answer.
pub async fn probe(typed: &str) -> Probe {
    let origin = match parse_address(typed) {
        Ok(origin) => origin,
        Err(e) => {
            return Probe::Refused {
                message: e.user_message().into(),
            }
        }
    };
    judge(&origin, fetch(&origin).await)
}

fn judge(origin: &str, found: Result<Instance, NoInstance>) -> Probe {
    let refused = |message: String| Probe::Refused { message };
    let found = match found {
        Ok(found) => found,
        Err(NoInstance::Unreachable) => {
            return refused(format!("Nothing answers at {origin}. Is Atlas running?"))
        }
        Err(NoInstance::OtherName) => {
            return refused(format!(
                "{origin} is an Atlas server set up under another address. \
                 Use the one in its APP_URL."
            ))
        }
        Err(NoInstance::Secure(url)) => {
            return Probe::Elsewhere {
                message: format!("This server is at {url}."),
                url,
            }
        }
        Err(NoInstance::NotAtlas) => {
            return refused(format!(
                "There is no Atlas server at {origin}, or it needs an update."
            ))
        }
        Err(NoInstance::TooNew) => {
            return refused("This server needs a newer version of Atlas on this computer.".into())
        }
    };

    let url = if found.url == origin {
        origin.to_string()
    } else if is_loopback_origin(&found.url) && is_loopback_origin(origin) {
        // `localhost` and `127.0.0.1` are one server when the port agrees, and
        // its own name for itself is the one its links and tokens carry.
        if port(&found.url) != port(origin) {
            return elsewhere(&found.url);
        }
        found.url.clone()
    } else if is_loopback_origin(&found.url) {
        // Its address means "this computer" to whoever reads it, and this is
        // not the computer it runs on.
        return refused(format!(
            "This server is set up for its own computer only. Set APP_URL on it to {origin}."
        ));
    } else {
        return elsewhere(&found.url);
    };

    if found.needs_setup {
        return Probe::NeedsSetup {
            setup_url: format!("{url}/setup"),
            url,
            message: "This server has no account yet.".into(),
        };
    }
    Probe::Ready {
        url,
        features: found.features,
    }
}

/// "This server calls itself …", offered only when that address can be used.
fn elsewhere(claims: &str) -> Probe {
    let message = format!("This server calls itself {claims}.");
    match parse_address(claims) {
        Ok(url) => Probe::Elsewhere { url, message },
        Err(e) => Probe::Refused {
            message: format!("{message} {e}"),
        },
    }
}

fn port(origin: &str) -> Option<u16> {
    url::Url::parse(origin)
        .ok()
        .and_then(|url| url.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#"{"product":"atlas","edition":"community","protocol":1,
        "url":"http://localhost:8000","needsSetup":false,"registration":"invite",
        "features":{"sync":true,"chat":false,"teleport":true,"odd":"yes"}}"#;

    fn at(origin: &str, body: &str) -> Probe {
        judge(origin, read_answer(200, body.as_bytes()))
    }

    fn message(probe: Probe) -> String {
        match probe {
            Probe::Refused { message }
            | Probe::Elsewhere { message, .. }
            | Probe::NeedsSetup { message, .. } => message,
            Probe::Ready { .. } => panic!("expected a message"),
        }
    }

    #[test]
    fn a_server_at_its_own_address_is_ready() {
        let Probe::Ready { url, features } = at("http://localhost:8000", BODY) else {
            panic!("ready");
        };
        assert_eq!(url, "http://localhost:8000");
        assert_eq!(features.get("sync"), Some(&true));
        // Read without complaint, whatever it turns out to mean.
        assert_eq!(features.get("teleport"), Some(&true));
        assert_eq!(features.get("odd"), None);
    }

    #[test]
    fn two_names_for_this_computer_are_one_server() {
        let Probe::Ready { url, .. } = at("http://127.0.0.1:8000", BODY) else {
            panic!("ready");
        };
        assert_eq!(url, "http://localhost:8000", "its own name is the one used");
        assert!(matches!(
            at("http://127.0.0.1:9000", BODY),
            Probe::Elsewhere { .. }
        ));
    }

    #[test]
    fn a_server_left_at_its_default_address_is_not_offered() {
        // Offering localhost would sign the person in at their own computer.
        assert_eq!(
            at("https://192.168.0.229:8000", BODY),
            Probe::Refused {
                message: "This server is set up for its own computer only. \
                          Set APP_URL on it to https://192.168.0.229:8000."
                    .into()
            }
        );
    }

    #[test]
    fn a_server_with_another_address_offers_it_only_when_it_can_be_used() {
        let named = |url: &str| BODY.replace("http://localhost:8000", url);
        assert_eq!(
            at("https://10.0.0.5", &named("https://atlas.example.com/")),
            Probe::Elsewhere {
                url: "https://atlas.example.com".into(),
                message: "This server calls itself https://atlas.example.com.".into()
            }
        );
        let plain = at("https://10.0.0.5", &named("http://atlas.example.com"));
        assert!(matches!(plain, Probe::Refused { .. }));
        assert!(message(plain).contains("Use https"));
    }

    #[test]
    fn a_server_nobody_has_set_up_offers_its_setup_page() {
        let body = BODY.replace(r#""needsSetup":false"#, r#""needsSetup":true"#);
        let Probe::NeedsSetup { setup_url, .. } = at("http://localhost:8000", &body) else {
            panic!("needs setup");
        };
        assert_eq!(setup_url, "http://localhost:8000/setup");
    }

    #[test]
    fn every_other_answer_says_what_is_wrong() {
        let says = |status: u16, body: &str| {
            message(judge(
                "http://localhost:8000",
                read_answer(status, body.as_bytes()),
            ))
        };
        assert!(says(400, "Bad Request").contains("under another address"));
        // A JSON 400 is some other program's.
        assert!(says(400, r#"{"error":"no"}"#).contains("no Atlas server"));
        assert!(says(200, "<!doctype html>").contains("or it needs an update"));
        assert!(says(200, r#"{"product":"other"}"#).contains("no Atlas server"));
        assert!(says(200, "[]").contains("no Atlas server"));
        assert!(
            says(200, &BODY.replace(r#""protocol":1"#, r#""protocol":2"#))
                .contains("newer version of Atlas")
        );
        assert!(
            message(judge("http://localhost:8000", Err(NoInstance::Unreachable)))
                .contains("Nothing answers")
        );
    }

    #[test]
    fn only_a_redirect_to_https_on_the_same_host_is_an_address() {
        assert_eq!(
            secure_twin("http://localhost:8000", "https://localhost/api/instance").as_deref(),
            Some("https://localhost")
        );
        assert_eq!(
            secure_twin("http://localhost:8000", "https://evil.example/api/instance"),
            None
        );
        assert_eq!(secure_twin("http://localhost:8000", "/login"), None);
    }
}
