use iri_string::types::UriStr;
use lazy_static::lazy_static;
use regex::Regex;
use std::net::IpAddr;

pub(crate) fn parse_ip_address(input: &str) -> Option<IpAddr> {
    input.parse().ok()
}

#[cfg(test)]
pub(crate) fn is_ip_address(input: &str) -> bool {
    parse_ip_address(input).is_some()
}

pub(crate) const MAX_DNS_NAME_LENGTH: usize = 253;

lazy_static! {
    static ref UUID_RE: Regex =
        Regex::new(r"\A[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\z").unwrap();
}

pub(crate) fn is_fqdn(input: &str) -> bool {
    let domain = input.strip_suffix('.').unwrap_or(input);
    if domain.len() > MAX_DNS_NAME_LENGTH {
        return false;
    }
    let Some((hostname, suffix)) = domain.rsplit_once('.') else {
        return false;
    };
    if !(2..=63).contains(&suffix.len()) || !suffix.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    hostname.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

pub(crate) fn parse_http_url(input: &str) -> Option<&UriStr> {
    let bytes = input.as_bytes();
    let is_http = bytes
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http://"));
    let is_https = bytes
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"https://"));
    if !is_http && !is_https {
        return None;
    }

    let url = UriStr::new(input).ok()?;
    let authority = url.authority_components()?;
    if authority.host().is_empty() {
        return None;
    }
    if authority
        .port()
        .is_some_and(|port| !port.is_empty() && port.parse::<u16>().is_err())
    {
        return None;
    }
    Some(url)
}

#[cfg(test)]
pub(crate) fn is_http_url(input: &str) -> bool {
    parse_http_url(input).is_some()
}

pub(crate) fn is_prefixed_hex(input: &str) -> bool {
    input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
        .is_some_and(|digits| {
            !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        })
}

pub(crate) fn is_uuid(input: &str) -> bool {
    input.len() == 36 && UUID_RE.is_match(input)
}
