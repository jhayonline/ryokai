//! What this service will point a browser at, and where it will send the result.
//!
//! The NetworkPolicy around the pod is the real boundary: it lets traffic out to the
//! public internet only. This is a second line behind it, so that a mistake in the
//! policy, or a run outside the cluster, cannot turn the browser into a way to read
//! internal services.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// Why an address was refused, in words for the project page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotHttp,
    NotPublic,
    Unresolvable,
    UploadElsewhere,
}

impl Refusal {
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::NotHttp => "Only http and https addresses can be pictured",
            Self::NotPublic => "The address is not on the public internet",
            Self::Unresolvable => "The address could not be found",
            Self::UploadElsewhere => "The upload address is not Ryokai's storage",
        }
    }
}

/// Whether an IP is somewhere a public website could be.
#[must_use]
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(v6),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        // Carrier-grade NAT, which clusters commonly use for pods and services.
        || (a == 100 && (64..=127).contains(&b))
        // "This network", and the benchmarking and reserved ranges.
        || a == 0
        || (a == 198 && (b == 18 || b == 19))
        || a >= 240)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local, fc00::/7.
        || (first & 0xfe00) == 0xfc00
        // Link local, fe80::/10.
        || (first & 0xffc0) == 0xfe80
        // Documentation, 2001:db8::/32.
        || (first == 0x2001 && ip.segments()[1] == 0x0db8))
}

/// Checks a site address: http or https, and every address it resolves to public.
///
/// `allow_private` exists for tests that serve a page from localhost; it is never set
/// in the cluster.
///
/// # Errors
///
/// Returns the [`Refusal`] the page should show.
pub async fn check_site(address: &str, allow_private: bool) -> Result<Url, Refusal> {
    let url = Url::parse(address).map_err(|_| Refusal::NotHttp)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Refusal::NotHttp);
    }
    if allow_private {
        return Ok(url);
    }
    let port = url.port_or_known_default().ok_or(Refusal::NotHttp)?;
    let addresses: Vec<IpAddr> = match url.host() {
        Some(Host::Ipv4(ip)) => vec![IpAddr::V4(ip)],
        Some(Host::Ipv6(ip)) => vec![IpAddr::V6(ip)],
        Some(Host::Domain(name)) => tokio::net::lookup_host((name, port))
            .await
            .map_err(|_| Refusal::Unresolvable)?
            .map(|socket| socket.ip())
            .collect(),
        None => return Err(Refusal::NotHttp),
    };
    if addresses.is_empty() {
        return Err(Refusal::Unresolvable);
    }
    if addresses.into_iter().all(is_public) {
        Ok(url)
    } else {
        Err(Refusal::NotPublic)
    }
}

/// Checks the upload address is under the configured storage origin, so the service
/// cannot be used to send a page's picture anywhere else.
///
/// # Errors
///
/// [`Refusal::UploadElsewhere`] otherwise.
pub fn check_upload(address: &str, storage_origin: &str) -> Result<Url, Refusal> {
    let url = Url::parse(address).map_err(|_| Refusal::UploadElsewhere)?;
    let origin = Url::parse(storage_origin).map_err(|_| Refusal::UploadElsewhere)?;
    if url.origin() == origin.origin() {
        Ok(url)
    } else {
        Err(Refusal::UploadElsewhere)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn private_and_internal_addresses_are_not_public() {
        for ip in [
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "198.18.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "102.176.65.10", "2606:4700:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn only_public_http_sites_are_pictured() {
        assert_eq!(
            check_site("file:///etc/passwd", false).await,
            Err(Refusal::NotHttp)
        );
        assert_eq!(
            check_site("javascript:alert(1)", false).await,
            Err(Refusal::NotHttp)
        );
        assert_eq!(check_site("not a url", false).await, Err(Refusal::NotHttp));
        assert_eq!(
            check_site("http://169.254.169.254/latest/meta-data", false).await,
            Err(Refusal::NotPublic)
        );
        assert_eq!(
            check_site("http://[::1]:8080/", false).await,
            Err(Refusal::NotPublic)
        );
        assert_eq!(
            check_site("http://localhost:3001/", false).await,
            Err(Refusal::NotPublic)
        );
        assert!(check_site("http://localhost:3001/", true).await.is_ok());
    }

    #[test]
    fn uploads_go_only_to_the_storage_origin() {
        let storage = "http://object-storage.ryokai-system:8333";
        assert!(
            check_upload(
                "http://object-storage.ryokai-system:8333/ryokai/previews/a.webp?X-Amz-Signature=x",
                storage
            )
            .is_ok()
        );
        for elsewhere in [
            "http://evil.example/upload",
            "https://object-storage.ryokai-system:8333/x",
            "http://object-storage.ryokai-system:9000/x",
            "http://object-storage.ryokai-system.evil.example:8333/x",
        ] {
            assert_eq!(
                check_upload(elsewhere, storage),
                Err(Refusal::UploadElsewhere),
                "{elsewhere}"
            );
        }
    }
}
