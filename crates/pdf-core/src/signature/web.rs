//! The requests signatures need (section 6.17, ADR 0054): whether a certificate was
//! withdrawn, and a time stamp. Nothing else in Lectrix's core goes online.
//!
//! What is asked for a certificate in a document goes to an address the certificate names.
//! Those are asked only for certificates that lead to a trusted one, and only at addresses
//! of the internet ([`Reach::Internet`]): a document can't have Lectrix knock on the doors
//! of the network it is read in.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Once;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{CONTENT_TYPE, LOCATION};
use reqwest::{Url, redirect};

/// The longest one request takes.
const LONGEST: Duration = Duration::from_secs(10);
const LONGEST_CONNECT: Duration = Duration::from_secs(5);
/// How often a server may send Lectrix on to another address.
const MOST_REDIRECTS: usize = 3;

/// A request: a GET, or a POST of `body` (its type, and the bytes).
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub url: &'a str,
    pub body: Option<(&'static str, &'a [u8])>,
    /// The most bytes an answer may have.
    pub most: usize,
    /// When to give up.
    pub until: Instant,
}

/// Why there is no answer, for the log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NoAnswer(pub String);

pub trait Web: Send + Sync {
    fn fetch(&self, request: &Request<'_>) -> Result<Vec<u8>, NoAnswer>;
}

/// Where requests may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Addresses of the internet only.
    Internet,
    /// This computer and its network too: for addresses the user gave.
    Anywhere,
}

/// HTTP and HTTPS.
#[derive(Debug, Clone, Copy)]
pub struct Http(pub Reach);

impl Web for Http {
    fn fetch(&self, request: &Request<'_>) -> Result<Vec<u8>, NoAnswer> {
        let until = request.until.min(Instant::now() + LONGEST);
        let left = until.saturating_duration_since(Instant::now());
        let url = address(request.url)?;
        let host = url.host_str().unwrap_or_default().to_owned();
        let body = request.body.map(|(kind, bytes)| (kind, bytes.to_vec()));
        let (reach, most) = (self.0, request.most);
        // On a thread of its own: looking a name up can't be told to stop, and `reqwest`
        // may not wait inside the app's asynchronous runtime.
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            // (Nobody may be waiting any more.)
            let _ = send.send(follow(url, body, reach, most, until));
        });
        receive
            .recv_timeout(left)
            .unwrap_or_else(|_| Err(NoAnswer("no answer in time".into())))
            .map_err(|e| NoAnswer(format!("{host}: {e}")))
    }
}

/// An address that may be asked: http or https, and no name and password in it.
pub fn address(text: &str) -> Result<Url, NoAnswer> {
    let url = Url::parse(text.trim()).map_err(|_| NoAnswer("not a web address".into()))?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|h| !h.is_empty())
        && url.username().is_empty()
        && url.password().is_none();
    if plain {
        Ok(url)
    } else {
        Err(NoAnswer("not an address to ask".into()))
    }
}

fn follow(
    mut url: Url,
    body: Option<(&'static str, Vec<u8>)>,
    reach: Reach,
    most: usize,
    until: Instant,
) -> Result<Vec<u8>, NoAnswer> {
    let failed = |e: reqwest::Error| NoAnswer(e.without_url().to_string());
    for _ in 0..=MOST_REDIRECTS {
        let client = client(&url, reach)?;
        let left = until.saturating_duration_since(Instant::now());
        let request = match &body {
            Some((kind, bytes)) => client
                .post(url.clone())
                .header(CONTENT_TYPE, *kind)
                .body(bytes.clone()),
            None => client.get(url.clone()),
        };
        let mut response = request.timeout(left).send().map_err(failed)?;
        let status = response.status();
        if status.is_redirection() {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| url.join(l).ok())
                .ok_or_else(|| NoAnswer(format!("status {status}")))?;
            url = address(next.as_str())?;
            continue;
        }
        if !status.is_success() {
            return Err(NoAnswer(format!("status {status}")));
        }
        let mut out = Vec::new();
        Read::by_ref(&mut response)
            .take(most as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|e| NoAnswer(e.to_string()))?;
        if out.len() > most {
            return Err(NoAnswer(format!("an answer of more than {most} bytes")));
        }
        return Ok(out);
    }
    Err(NoAnswer("sent on too often".into()))
}

/// A client that goes to `url` only where `reach` lets it: to the addresses looked up and
/// judged here, not to what the name may mean a moment later.
fn client(url: &Url, reach: Reach) -> Result<Client, NoAnswer> {
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        // The updater does the same; whoever comes first has set it for both.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let mut builder = Client::builder()
        .user_agent("Lectrix")
        .redirect(redirect::Policy::none())
        .referer(false)
        .connect_timeout(LONGEST_CONNECT);
    // Behind a proxy a name may be known to the proxy alone. Then there is no address here,
    // so only the proxy can be connected to: a name that is looked up in vain now can't
    // become one of the local network when it is looked up again.
    let addresses = url.socket_addrs(|| None).unwrap_or_default();
    if reach == Reach::Internet && !addresses.iter().all(|a| of_the_internet(a.ip())) {
        return Err(NoAnswer("an address of the local network".into()));
    }
    if addresses.iter().any(|a| !of_the_internet(a.ip())) {
        builder = builder.no_proxy();
    }
    if let Some(host) = url.domain() {
        builder = builder.resolve_to_addrs(host, &addresses);
    }
    builder.build().map_err(|e| NoAnswer(e.to_string()))
}

/// Whether `ip` is one of the internet, not of this computer or the network it is in.
fn of_the_internet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            // (198.18.0.0/15 is let through: proxies and VPN apps answer with it for names
            // they connect themselves, and no network has it.)
            !(ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0))
        }
        IpAddr::V6(ip) => match embedded(ip) {
            Some(v4) => of_the_internet(IpAddr::V4(v4)),
            None => {
                !(ip.is_unspecified()
                    || ip.is_loopback()
                    || ip.is_multicast()
                    || ip.is_unique_local()
                    || ip.is_unicast_link_local()
                    // Site-local, no longer given out.
                    || ip.segments()[0] & 0xffc0 == 0xfec0)
            }
        },
    }
}

/// The IPv4 address an IPv6 one stands for: mapped, compatible, translated (NAT64) or 6to4.
fn embedded(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let v4 = |high: u16, low: u16| {
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        Some(Ipv4Addr::new(a, b, c, d))
    };
    match s {
        [0, 0, 0, 0, 0, 0 | 0xffff, high, low] if high != 0 => v4(high, low),
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => v4(high, low),
        [0x2002, high, low, ..] => v4(high, low),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses_are_told_apart() {
        for local in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "::1",
            "::",
            "::ffff:192.168.1.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::",
            "fe80::1",
            "fd00::1",
            "fec0::1",
            "ff02::1",
        ] {
            assert!(!of_the_internet(local.parse().unwrap()), "{local}");
        }
        for public in [
            "93.184.216.34",
            "198.18.0.7",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(of_the_internet(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn only_web_addresses_are_asked() {
        for bad in [
            "",
            "ocsp.example.com",
            "ldap:///CN=Example",
            "file:///C:/a.crl",
            "http://ada:secret@example.com/",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
        assert!(address(" http://ocsp.example.com/a ").is_ok());
    }

    #[test]
    fn a_document_cant_reach_the_local_network() {
        let ask = |url| {
            Http(Reach::Internet).fetch(&Request {
                url,
                body: None,
                most: 100,
                until: Instant::now() + Duration::from_secs(5),
            })
        };
        for url in [
            "http://127.0.0.1:9/",
            "http://localhost:9/",
            "http://0x7f.1:9/",
            "http://[::1]:9/",
        ] {
            let e = ask(url).unwrap_err();
            assert!(e.0.contains("local network"), "{url}: {e}");
        }
        // A name nobody knows: an answer all the same, at once or in time.
        assert!(ask("http://nobody.invalid/").is_err());
    }
}
