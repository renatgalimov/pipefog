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

lazy_static! {
    static ref UUID_RE: Regex =
        Regex::new(r"\A[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\z").unwrap();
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
