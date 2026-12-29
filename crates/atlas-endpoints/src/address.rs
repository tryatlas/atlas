//! The address a person types, turned into an origin.

use url::{Host, Url};

/// Why a typed address cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    Empty,
    /// Not an address, or a scheme that is not the web's.
    Invalid,
    /// `user:password@host`: a credential in an address is one that gets shown.
    Credentials,
    /// Plain `http` to a computer that is not on a private network.
    Plaintext,
}

impl AddressError {
    pub fn user_message(self) -> &'static str {
        match self {
            Self::Empty => "Type the server's address.",
            Self::Invalid => {
                "That is not a server address. Try something like http://localhost:8000."
            }
            Self::Credentials => "Leave the user name and password out of the address.",
            Self::Plaintext => {
                "Use https for a server on the internet. Your sign-in would travel in the open."
            }
        }
    }
}

impl std::fmt::Display for AddressError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.user_message())
    }
}

impl std::error::Error for AddressError {}

/// Turn what a person typed into an origin: scheme, host and port, no slash.
///
/// With no scheme, a loopback host is `http` and any other is `https`. Path,
/// query and fragment are dropped. Plain `http` is accepted for a loopback host
/// and for an address on a private network, never for any other: everything a
/// client sends rides on this address, the credential included. Whoever signs
/// a person in over [`is_unencrypted_origin`] has to tell them first.
pub fn parse_address(typed: &str) -> Result<String, AddressError> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(AddressError::Empty);
    }
    let url = if typed.contains("://") {
        Url::parse(typed).map_err(|_| AddressError::Invalid)?
    } else {
        // Read once to learn the host, then again under the scheme it earns.
        let https = Url::parse(&format!("https://{typed}")).map_err(|_| AddressError::Invalid)?;
        if is_loopback(&https) {
            Url::parse(&format!("http://{typed}")).map_err(|_| AddressError::Invalid)?
        } else {
            https
        }
    };
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(AddressError::Invalid);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AddressError::Credentials);
    }
    if url.scheme() == "http" && !is_loopback(&url) && !is_private(&url) {
        return Err(AddressError::Plaintext);
    }
    Ok(url.origin().ascii_serialization())
}

/// Is this already an origin a person could have signed in at, exactly as
/// [`parse_address`] returns one? What is read back from a file is held to it.
pub fn is_usable_origin(url: &str) -> bool {
    parse_address(url).as_deref() == Ok(url)
}

/// Does this origin mean "the computer reading it"?
pub fn is_loopback_origin(origin: &str) -> bool {
    Url::parse(origin).is_ok_and(|url| is_loopback(&url))
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Is this origin an address on a private network? By number only: a name says
/// nothing about where it leads.
pub fn is_private_origin(origin: &str) -> bool {
    Url::parse(origin).is_ok_and(|url| is_private(&url))
}

/// Does what is sent to this origin cross a network in the open?
pub fn is_unencrypted_origin(origin: &str) -> bool {
    Url::parse(origin).is_ok_and(|url| url.scheme() == "http" && !is_loopback(&url))
}

/// The ranges a self-hosted server itself answers to by number: `10.0.0.0/8`,
/// `172.16.0.0/12`, `192.168.0.0/16` and `fc00::/7`.
fn is_private(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_private(),
        Some(Host::Ipv6(ip)) => ip.segments()[0] & 0xfe00 == 0xfc00,
        Some(Host::Domain(_)) | None => false,
    }
}

/// The part of an origin a person recognises: host, and port when it has one.
pub fn host_label(origin: &str) -> String {
    origin
        .split_once("://")
        .map_or(origin, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_scheme_follows_the_host() {
        for (typed, origin) in [
            ("localhost:8000", "http://localhost:8000"),
            ("127.0.0.1:8000", "http://127.0.0.1:8000"),
            ("[::1]:8000", "http://[::1]:8000"),
            ("atlas.example.com", "https://atlas.example.com"),
            ("192.168.0.10:8000", "https://192.168.0.10:8000"),
        ] {
            assert_eq!(parse_address(typed).as_deref(), Ok(origin), "{typed}");
        }
    }

    #[test]
    fn only_the_origin_is_kept() {
        assert_eq!(
            parse_address("  HTTPS://Atlas.Example.com:8443/timeline?org=1#x  ").as_deref(),
            Ok("https://atlas.example.com:8443")
        );
        assert_eq!(
            parse_address("http://localhost:8000/").as_deref(),
            Ok("http://localhost:8000")
        );
    }

    #[test]
    fn plain_http_stays_on_this_computer_or_a_private_network() {
        for typed in [
            "http://atlas.example.com",
            "http://localhost.example.com",
            "http://192.168.0.229.example.com",
            "http://8.8.8.8:8000",
            "http://172.32.0.1",
            "http://[2001:db8::1]:8000",
        ] {
            assert_eq!(
                parse_address(typed),
                Err(AddressError::Plaintext),
                "{typed}"
            );
        }
        for typed in [
            "http://127.1.2.3:9",
            "http://192.168.0.229:8000",
            "http://10.0.0.1",
            "http://172.16.0.1:8000",
            "http://[fd00::1]:8000",
        ] {
            assert_eq!(parse_address(typed).as_deref(), Ok(typed), "{typed}");
        }
    }

    #[test]
    fn only_http_to_another_computer_is_unencrypted() {
        assert!(is_unencrypted_origin("http://192.168.0.229:8000"));
        assert!(!is_unencrypted_origin("https://192.168.0.229:8000"));
        assert!(!is_unencrypted_origin("http://localhost:8000"));
    }

    #[test]
    fn a_usable_origin_is_one_parsing_leaves_alone() {
        assert!(is_usable_origin("http://localhost:8000"));
        assert!(!is_usable_origin("http://localhost:8000/"));
        assert!(!is_usable_origin("http://atlas.example.com"));
    }

    #[test]
    fn what_is_not_an_address_is_refused() {
        assert_eq!(parse_address("   "), Err(AddressError::Empty));
        assert_eq!(parse_address("ftp://localhost"), Err(AddressError::Invalid));
        assert_eq!(
            parse_address("file:///etc/passwd"),
            Err(AddressError::Invalid)
        );
        assert_eq!(parse_address("not an address"), Err(AddressError::Invalid));
        assert_eq!(
            parse_address("https://me:secret@atlas.example.com"),
            Err(AddressError::Credentials)
        );
        // The host is what follows the `@`, whatever comes before it.
        assert_eq!(
            parse_address("http://localhost@evil.example"),
            Err(AddressError::Credentials)
        );
    }

    #[test]
    fn a_host_label_drops_the_scheme() {
        assert_eq!(host_label("http://localhost:8000"), "localhost:8000");
        assert_eq!(host_label("https://atlas.example.com"), "atlas.example.com");
    }
}
