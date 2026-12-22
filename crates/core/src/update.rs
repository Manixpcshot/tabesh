//! The rules of self-updating that need no network or Windows: which release is
//! newer, and what a download must hash to.

/// `v1.2.3` or `1.2.3`.
fn parse_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut version = [0; 3];
    for number in &mut version {
        *number = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

/// Whether `candidate` is a later release than `current`. Anything that is not
/// a plain version number is never newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!(
        (parse_version(candidate), parse_version(current)),
        (Some(candidate), Some(current)) if candidate > current
    )
}

/// The hash in a GitHub asset digest, `sha256:<64 hex digits>`.
pub fn parse_sha256(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(hash)
}

/// The proxy to use for `https` addresses, as `host:port`, from the text of
/// Windows' system proxy setting. VPN apps write it in shapes that WinHTTP
/// rejects, such as `http://127.0.0.1:10809/`. SOCKS proxies are not supported.
pub fn https_proxy(setting: &str) -> Option<String> {
    let entries = || setting.split([';', ' ']).filter(|entry| !entry.is_empty());
    let entry = entries()
        .find_map(|entry| entry.strip_prefix("https="))
        .or_else(|| entries().find_map(|entry| entry.strip_prefix("http=")))
        .or_else(|| entries().find(|entry| !entry.contains('=')))?;
    let address = match entry.split_once("://") {
        Some((scheme, _)) if scheme.starts_with("socks") => return None,
        Some((_, address)) => address,
        None => entry,
    };
    let address = address.trim_end_matches('/');
    let (host, port) = address.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    (!host.is_empty() && !host.contains('/') && port > 0).then(|| address.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("v0.3.10", "0.3.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(!is_newer("v0.3.9", "0.3.9"));
        assert!(!is_newer("v0.2.2", "0.3.0"));
        assert!(!is_newer("v2", "0.1.0"));
        assert!(!is_newer("v1.0.0-beta", "0.1.0"));
    }

    #[test]
    fn reads_asset_digests() {
        let digest = format!("sha256:{}", "0aF1".repeat(16));
        assert_eq!(
            parse_sha256(&digest).map(|h| (h[0], h[1], h[31])),
            Some((0x0a, 0xf1, 0xf1))
        );
        assert_eq!(parse_sha256("sha256:abc"), None);
        assert_eq!(parse_sha256(&format!("md5:{}", "0".repeat(64))), None);
        assert_eq!(parse_sha256(&format!("sha256:{}", "+1".repeat(32))), None);
    }

    #[test]
    fn cleans_the_system_proxy() {
        let local = Some("127.0.0.1:10809".to_string());
        for setting in [
            "127.0.0.1:10809",
            "http://127.0.0.1:10809/",
            " 127.0.0.1:10809/ ",
            "http=127.0.0.1:1;https=http://127.0.0.1:10809/;socks=127.0.0.1:2",
            "http=127.0.0.1:10809;socks=127.0.0.1:2",
        ] {
            assert_eq!(https_proxy(setting), local, "{setting}");
        }
        assert_eq!(https_proxy("[::1]:80"), Some("[::1]:80".to_string()));
        for setting in [
            "",
            "socks=127.0.0.1:2",
            "socks5://127.0.0.1:2",
            "127.0.0.1",
            "127.0.0.1:",
            ":80",
        ] {
            assert_eq!(https_proxy(setting), None, "{setting}");
        }
    }
}
