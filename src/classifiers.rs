use lazy_static::lazy_static;
use regex::Regex;

lazy_static! {
    static ref UUID_RE: Regex =
        Regex::new(r"\A[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\z").unwrap();
}

pub(crate) fn is_uuid(input: &str) -> bool {
    input.len() == 36 && UUID_RE.is_match(input)
}
