use chrono::{DateTime, FixedOffset, TimeDelta, TimeZone, Utc};
use data_encoding::BASE32_NOPAD;
use lazy_static::lazy_static;
use rand::Rng;
use regex::Regex;
use serde_json::{Deserializer, Value};
use sha3::{
    digest::{ExtendableOutput, Update, XofReader},
    Shake256,
};
use std::collections::HashMap;

mod classifiers;
use classifiers::{
    is_fqdn, is_prefixed_hex, is_uuid, parse_http_url, parse_ip_address, MAX_DNS_NAME_LENGTH,
};
use iri_string::types::UriStr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Computes a SHAKE256 hash of the input and returns the requested number of bytes.
pub(crate) fn shake256_hash(input: &[u8], output_len: usize) -> Vec<u8> {
    let mut hasher = Shake256::default();
    hasher.update(input);
    let mut reader = hasher.finalize_xof();
    let mut output = vec![0u8; output_len];
    XofReader::read(&mut reader, &mut output);
    output
}
use std::io::{self, Read, Write};
#[cfg(test)]
use std::sync::Mutex;
use std::sync::RwLock;

/// Syllables used for obfuscating lowercase words.
pub(crate) const SYLLABLES: &[&str] = &[
    "plac", "most", "sam", "ke", "uth", "arl ", "het", "giv", "fa", "first", "own ", "li", "van",
    "form ", "pres", "ond", "men ", "bef", "old ", "agr", "must", "two", "ight ", "mak", "cons",
    "nat", "den", "rem", "inst", "eb", "itt", "iss", "tak", "ars", "ap", "app", "iz", "wher", "ec",
    "mad", "cont", "pe", "such", "lik", "ung", "rec", "gen", "now", "how", "urs", "wa", "ver",
    "than", "don", "com", "mo", "ught", "pa", "min", "vi", "comm", "sho", "thes", "ents", "then",
    "aft", "fe", "ek", "ha", "ins", "ep", "ich", "acc", "elf", "ans", "can", "ass", "att", "ni",
    "ex", "work", "par", "ef", "te", "part ", "ho", "onl", "des", "vo", "tim", "ib", "lo", "has",
    "tho", "proj", "ert", "gre", "ord", "off ", "stat ", "what", "ort", "der", "eg", "gut", "ach",
    "art", "si", "ett", "ern", "als", "enb", "bo", "ud", "ys", "them", "som", "mor", "act", "unt",
    "who", "ac", "ak", "ik", "ish ", "ast", "when", "erg", "po", "ne", "ard", "will", "go", "ugh",
    "ro", "um", "da", "ens", "ow", "ja", "my", "ind", "ok", "op", "wo", "anc", "ill", "abl",
    "ther", "fo", "she", "av", "him", "ot", "oth", "ig", "ov", "its", "ell", "wer", "enc", "ma",
    "man", "di", "od", "end", "do", "up", "re", "no", "im", "le", "ab", "om", "sa", "ul", "ant",
    "co", "if", "uld", "ist ", "hav", "ons ", "la", "we", "from", "me", "had", "but", "her",
    "which", "so", "ag", "int", "se", "est", "ol", "os", "qu", "un", "this", "ev", "ect", "ers",
    "iv", "em", "not", "am", "by", "ess", "und", "ad", "il", "his", "ir", "all", "for", "was",
    "id", "de", "with", "et", "that", "be", "ut", "ic", "us", "el", "ur", "he", "ent", "as", "or",
    "al", "ar", "is", "an", "u", "ing", "at", "it", "es", "to", "and", "en", "on", "of", "ed ",
    "o", "in", "er", "i", "a", "y", "the", "e",
];

/// Common TLDs used for obfuscating email addresses.
pub(crate) const COMMON_TLDS: &[&str] = &["com", "org", "net", "edu", "gov", "io", "co", "info"];

/// Detects whether the provided string is composed entirely of ASCII lowercase
/// letters.
///
pub(crate) fn is_alpha_word(input: &str) -> bool {
    !input.is_empty() && input.chars().all(|c| c.is_ascii_lowercase())
}

/// Detects whether the provided string is composed entirely of ASCII uppercase
/// letters.
///
pub(crate) fn is_uppercase_word(input: &str) -> bool {
    !input.is_empty() && input.chars().all(|c| c.is_ascii_uppercase())
}

/// Detects whether the provided string is a capitalized word where the first
/// character is uppercase ASCII and the remaining characters are lowercase
/// ASCII.
pub(crate) fn is_capitalized_word(input: &str) -> bool {
    if input.is_empty() {
        return false;
    }
    let mut chars = input.chars();
    match chars.next() {
        Some(first) if first.is_ascii_uppercase() => chars.all(|c| c.is_ascii_lowercase()),
        _ => false,
    }
}

/// Detects whether the provided string is snake_case consisting of ASCII
/// lowercase letters and underscores with at least one underscore.
pub(crate) fn is_snake_case_word(input: &str) -> bool {
    if input.is_empty() {
        return false;
    }
    let mut has_underscore = false;
    for c in input.chars() {
        if c == '_' {
            has_underscore = true;
        } else if !c.is_ascii_lowercase() {
            return false;
        }
    }
    has_underscore
}

/// Detects whether the provided string is a lowercase Base32 value. The string
/// must consist only of the characters `a`-`z` and `2`-`7` and have a length
/// greater than 16 characters.
pub(crate) fn is_base32_lowercase(input: &str) -> bool {
    input.len() > 16 && input.chars().all(|c| matches!(c, 'a'..='z' | '2'..='7'))
}

/// Detects whether the provided string is an uppercase Base32 value. The
/// string must consist only of the characters `A`-`Z` and `2`-`7` and have a
/// length greater than 16 characters.
pub(crate) fn is_base32_uppercase(input: &str) -> bool {
    input.len() > 16 && input.chars().all(|c| matches!(c, 'A'..='Z' | '2'..='7'))
}

lazy_static! {
    static ref EMAIL_RE: Regex =
        Regex::new(r"^[a-zA-Z0-9._-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").unwrap();
}

/// Detects whether the provided string is a valid email address.
/// Uses a simple regex pattern that matches common email formats.
pub(crate) fn is_email(input: &str) -> bool {
    EMAIL_RE.is_match(input)
}

/// Split a word into approximate English syllables using the same logic as the
/// helper in `bin/syllable_frequency.rs`.
pub(crate) fn rough_english_syllables(word: &str) -> Vec<String> {
    let mut syllables = Vec::new();
    let mut buffer = String::new();
    let chars: Vec<char> = word.chars().collect();
    let vowels = "aeiouy";

    let mut i = 0;
    while i < chars.len() {
        buffer.push(chars[i]);

        if vowels.contains(chars[i]) {
            let mut j = i + 1;
            while j < chars.len() && !vowels.contains(chars[j]) {
                buffer.push(chars[j]);
                j += 1;
            }
            syllables.push(std::mem::take(&mut buffer));
            i = j;
        } else {
            i += 1;
        }
    }

    if !buffer.is_empty() {
        syllables.push(buffer);
    }

    syllables
}

fn random_date_between_1970_and_now() -> DateTime<Utc> {
    let end = Utc::now().timestamp();
    let mut random_generator = rand::rng();
    let secs = random_generator.random_range(0..=end);
    Utc.timestamp_opt(secs, 0).single().unwrap()
}

lazy_static! {
    pub(crate) static ref NEW_DATE_BASELINE: RwLock<DateTime<Utc>> =
        RwLock::new(random_date_between_1970_and_now());
    static ref ORIGINAL_DATE_BASELINE: RwLock<Option<DateTime<Utc>>> = RwLock::new(None);
}

#[cfg(test)]
lazy_static! {
    pub(crate) static ref DATE_TEST_GUARD: Mutex<()> = Mutex::new(());
}

#[cfg(test)]
pub(crate) fn set_date_baselines(new_base: DateTime<Utc>) {
    *NEW_DATE_BASELINE
        .write()
        .expect("failed to write NEW_DATE_BASELINE") = new_base;
    *ORIGINAL_DATE_BASELINE
        .write()
        .expect("failed to write ORIGINAL_DATE_BASELINE") = None;
}

/// Attempts to parse a datetime string and returns the parsed datetime
/// along with the output format string to use for formatting.
/// Returns None if the input doesn't match any supported datetime format.
pub(crate) fn to_datetime(input: &str) -> Option<(DateTime<FixedOffset>, &'static str)> {
    // Try space + offset + microseconds format: "2025-12-29 13:18:43.470684+00:00"
    if input.contains('.') {
        if let Ok(parsed_datetime) = DateTime::parse_from_str(input, "%Y-%m-%d %H:%M:%S%.f%z") {
            let has_colon_offset = input
                .rfind(['+', '-'])
                .map(|pos| input[pos..].contains(':'))
                .unwrap_or(false);
            let output_format = if has_colon_offset {
                "%Y-%m-%d %H:%M:%S%.6f%:z"
            } else {
                "%Y-%m-%d %H:%M:%S%.6f%z"
            };
            let formatted = parsed_datetime.format(output_format).to_string();
            assert!(
                formatted == input,
                "Round-trip formatting failed for space+offset+microseconds format: input='{}', formatted='{}'",
                input,
                formatted
            );
            return Some((parsed_datetime, output_format));
        }
    }

    // Try space + offset format: "2025-10-02 17:41:16+00:00"
    if let Ok(parsed_datetime) = DateTime::parse_from_str(input, "%Y-%m-%d %H:%M:%S%z") {
        let has_colon_offset = input
            .rfind(['+', '-'])
            .map(|pos| input[pos..].contains(':'))
            .unwrap_or(false);
        let output_format = if has_colon_offset {
            "%Y-%m-%d %H:%M:%S%:z"
        } else {
            "%Y-%m-%d %H:%M:%S%z"
        };
        let formatted = parsed_datetime.format(output_format).to_string();
        assert!(
            formatted == input,
            "Round-trip formatting failed for space+offset format: input='{}', formatted='{}'",
            input,
            formatted
        );
        return Some((parsed_datetime, output_format));
    }

    // Try T + Z format with fractional seconds: "2025-12-29T13:18:43.470Z"
    if input.ends_with('Z') && input.contains('.') {
        let with_offset = input.replace('Z', "+00:00");
        if let Ok(parsed_datetime) =
            DateTime::parse_from_str(&with_offset, "%Y-%m-%dT%H:%M:%S%.f%z")
        {
            // Count decimal places to determine output format
            if let Some(dot_pos) = input.rfind('.') {
                let decimal_part = &input[dot_pos + 1..input.len() - 1]; // -1 to exclude 'Z'
                let precision = decimal_part.len();
                let output_format = match precision {
                    3 => "%Y-%m-%dT%H:%M:%S%.3fZ",
                    6 => "%Y-%m-%dT%H:%M:%S%.6fZ",
                    _ => "%Y-%m-%dT%H:%M:%S%.fZ",
                };
                let formatted = parsed_datetime
                    .with_timezone(&Utc)
                    .format(output_format)
                    .to_string();
                assert!(
                    formatted == input,
                    "Round-trip formatting failed for T+Z+fractional format: input='{}', formatted='{}'",
                    input,
                    formatted
                );
                return Some((parsed_datetime, output_format));
            }
        }
    }

    // Try T + offset format with fractional seconds: "2026-01-25T14:30:00.123456-0500"
    if input.contains('T') && input.contains('.') && !input.ends_with('Z') {
        if let Some(offset_pos) = input.rfind(['+', '-']) {
            if let Ok(parsed_datetime) = DateTime::parse_from_str(input, "%Y-%m-%dT%H:%M:%S%.f%z") {
                if let Some(dot_pos) = input.rfind('.') {
                    let decimal_part = &input[dot_pos + 1..offset_pos];
                    let precision = decimal_part.len();
                    let has_colon_offset = input[offset_pos..].contains(':');
                    let output_format = match (precision, has_colon_offset) {
                        (3, true) => "%Y-%m-%dT%H:%M:%S%.3f%:z",
                        (3, false) => "%Y-%m-%dT%H:%M:%S%.3f%z",
                        (6, true) => "%Y-%m-%dT%H:%M:%S%.6f%:z",
                        (6, false) => "%Y-%m-%dT%H:%M:%S%.6f%z",
                        (_, true) => "%Y-%m-%dT%H:%M:%S%.f%:z",
                        (_, false) => "%Y-%m-%dT%H:%M:%S%.f%z",
                    };
                    let formatted = parsed_datetime.format(output_format).to_string();
                    assert!(
                        formatted == input,
                        "Round-trip formatting failed for T+offset+fractional format: input='{}', formatted='{}'",
                        input,
                        formatted
                    );
                    return Some((parsed_datetime, output_format));
                }
            }
        }
    }

    // Try T + Z format: "2025-05-07T11:58:32Z"
    if input.ends_with('Z') && input.len() == 20 {
        // Replace Z with +00:00 for parsing
        let with_offset = input.replace('Z', "+00:00");
        if let Ok(parsed_datetime) = DateTime::parse_from_str(&with_offset, "%Y-%m-%dT%H:%M:%S%z") {
            let output_format = "%Y-%m-%dT%H:%M:%SZ";
            let formatted = parsed_datetime
                .with_timezone(&Utc)
                .format(output_format)
                .to_string();
            assert!(
                formatted == input,
                "Round-trip formatting failed for T+Z format: input='{}', formatted='{}'",
                input,
                formatted
            );
            return Some((parsed_datetime, output_format));
        }
    }

    None
}

/// Shift a datetime by whole seconds, or return None if it cannot be represented.
pub(crate) fn obfuscate_datetime(
    parsed_datetime: DateTime<FixedOffset>,
    output_format: &str,
) -> Option<String> {
    let original_timestamp = ORIGINAL_DATE_BASELINE
        .write()
        .expect("failed to write ORIGINAL_DATE_BASELINE")
        .get_or_insert_with(|| parsed_datetime.with_timezone(&Utc))
        .timestamp();
    let replacement_timestamp = NEW_DATE_BASELINE
        .read()
        .expect("failed to read NEW_DATE_BASELINE")
        .timestamp();
    let shift = TimeDelta::seconds(replacement_timestamp - original_timestamp);
    let shifted_datetime = parsed_datetime.checked_add_signed(shift)?;
    Some(shifted_datetime.format(output_format).to_string())
}

lazy_static! {
    static ref WORD_RE: Regex = Regex::new(r"[A-Za-z]+").unwrap();
}

fn hash_strings(value: &mut Value) {
    match value {
        Value::String(string_value) => {
            if let Some(url) = parse_http_url(string_value) {
                *string_value = obfuscate_http_url(url);
                return;
            }
            let input_len = string_value.len();
            let hash = shake256_hash(string_value.as_bytes(), input_len.max(32));
            if is_email(string_value) {
                *string_value = hash_to_email(&hash);
            } else if is_fqdn(string_value) {
                *string_value = hash_to_fqdn(&hash, string_value);
            } else if is_alpha_word(string_value) {
                *string_value = hash_to_syllables(&hash, input_len);
            } else if is_snake_case_word(string_value) {
                *string_value = hash_to_snake_case(string_value, &hash);
            } else if is_uppercase_word(string_value) {
                *string_value = hash_to_syllables(&hash, input_len).to_ascii_uppercase();
            } else if is_capitalized_word(string_value) {
                let hashed = hash_to_syllables(&hash, input_len);
                if hashed.is_empty() {
                    *string_value = hashed;
                } else {
                    let mut chars = hashed.chars();
                    if let Some(first) = chars.next() {
                        *string_value = first.to_ascii_uppercase().to_string() + chars.as_str();
                    } else {
                        *string_value = hashed;
                    }
                }
            } else if let Some(obfuscated_datetime) = to_datetime(string_value)
                .and_then(|(datetime, format)| obfuscate_datetime(datetime, format))
            {
                *string_value = obfuscated_datetime;
            } else if is_base32_uppercase(string_value) {
                *string_value = hash_to_base32_uppercase(&hash, input_len);
            } else if is_base32_lowercase(string_value) {
                *string_value = hash_to_base32_lowercase(&hash, input_len);
            } else if is_uuid(string_value) {
                *string_value = hash_to_uuid(&hash, string_value);
            } else if is_prefixed_hex(string_value) {
                *string_value = hash_to_prefixed_hex(&hash, string_value);
            } else if let Some(address) = parse_ip_address(string_value) {
                *string_value = hash_to_ip_address(&hash, address);
            } else {
                *string_value = hex::encode(&hash[..input_len / 2]);
            }
        }
        Value::Array(arr) => {
            for v in arr.iter_mut() {
                hash_strings(v);
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                hash_strings(v);
            }
        }
        _ => {}
    }
}

fn obfuscate_http_url(url: &UriStr) -> String {
    let authority = url
        .authority_components()
        .expect("HTTP URL has an authority");
    let mut url_component_hasher = Shake256::default();
    url_component_hasher.update(&shake256_hash(url.as_str().as_bytes(), 32));
    let push_masked_component = |replacement: &mut String, component: &str| {
        if component.is_empty() {
            return;
        }
        let mut component_hasher = url_component_hasher.clone();
        component_hasher.update(component.as_bytes());
        let mut component_digest = [0; 8];
        XofReader::read(&mut component_hasher.finalize_xof(), &mut component_digest);
        replacement.push_str(&hex::encode(component_digest));
    };
    let mut replacement = format!("{}://", url.scheme_str());
    if let Some(userinfo) = authority.userinfo() {
        let (username, password) = userinfo
            .split_once(':')
            .map_or((userinfo, None), |(username, password)| {
                (username, Some(password))
            });
        push_masked_component(&mut replacement, username);
        if let Some(password) = password {
            replacement.push(':');
            push_masked_component(&mut replacement, password);
        }
        replacement.push('@');
    }
    push_masked_component(&mut replacement, authority.host());
    replacement.push_str(".invalid");
    if let Some(port) = authority.port() {
        replacement.push(':');
        replacement.push_str(port);
    }

    if let Some(path) = url.path_str().strip_prefix('/') {
        for segment in path.split('/') {
            replacement.push('/');
            push_masked_component(&mut replacement, segment);
        }
    }
    if let Some(query) = url.query_str() {
        replacement.push('?');
        for (field_index, field) in query.split('&').enumerate() {
            if field_index != 0 {
                replacement.push('&');
            }
            if let Some((parameter_name, parameter_value)) = field.split_once('=') {
                push_masked_component(&mut replacement, parameter_name);
                replacement.push('=');
                push_masked_component(&mut replacement, parameter_value);
            } else {
                push_masked_component(&mut replacement, field);
            }
        }
    }
    if let Some(fragment) = url.fragment_str() {
        replacement.push('#');
        push_masked_component(&mut replacement, fragment);
    }
    replacement
}

fn hash_to_ip_address(hash: &[u8], address: IpAddr) -> String {
    match address {
        IpAddr::V4(_) => {
            const DOCUMENTATION_PREFIXES: [[u8; 3]; 3] =
                [[192, 0, 2], [198, 51, 100], [203, 0, 113]];
            const HOSTS_PER_BLOCK: usize = 254;
            let host_index = usize::from(u16::from_be_bytes([hash[0], hash[1]]))
                % (DOCUMENTATION_PREFIXES.len() * HOSTS_PER_BLOCK);
            let [first_octet, second_octet, third_octet] =
                DOCUMENTATION_PREFIXES[host_index / HOSTS_PER_BLOCK];
            let last_octet = (host_index % HOSTS_PER_BLOCK + 1) as u8;
            Ipv4Addr::new(first_octet, second_octet, third_octet, last_octet).to_string()
        }
        IpAddr::V6(_) => {
            let mut address_octets = [0; 16];
            address_octets[..4].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8]);
            address_octets[4..].copy_from_slice(&hash[..12]);
            Ipv6Addr::from(address_octets).to_string()
        }
    }
}

fn hash_to_fqdn(hash: &[u8], input: &str) -> String {
    const MASKED_SUFFIX: &str = ".invalid";
    let (domain, root_dot) = input
        .strip_suffix('.')
        .map_or((input, ""), |domain| (domain, "."));
    let (hostname, _) = domain.rsplit_once('.').expect("FQDN has a suffix");
    if hostname.len() + MASKED_SUFFIX.len() > MAX_DNS_NAME_LENGTH {
        return format!(
            "{}{MASKED_SUFFIX}{root_dot}",
            hash_to_syllables(&hash[..16], 16)
        );
    }

    let mut replacement =
        String::with_capacity(hostname.len() + MASKED_SUFFIX.len() + root_dot.len());
    let mut label_offset = 0;
    for label in hostname.split('.') {
        if label_offset != 0 {
            replacement.push('.');
        }
        let label_end = label_offset + label.len();
        replacement.push_str(&hash_to_syllables(
            &hash[label_offset..label_end],
            label.len(),
        ));
        label_offset = label_end + 1;
    }
    replacement.push_str(MASKED_SUFFIX);
    replacement.push_str(root_dot);
    replacement
}

fn hash_to_prefixed_hex(hash: &[u8], input: &str) -> String {
    let (prefix, digits) = input.split_at(2);
    let mut obfuscated_digits = hex::encode(&hash[..digits.len().div_ceil(2)]);
    obfuscated_digits.truncate(digits.len());
    let has_lowercase = digits.bytes().any(|digit| digit.is_ascii_lowercase());
    let has_uppercase = digits.bytes().any(|digit| digit.is_ascii_uppercase());
    if !has_lowercase && (has_uppercase || prefix == "0X") {
        obfuscated_digits.make_ascii_uppercase();
    }
    format!("{prefix}{obfuscated_digits}")
}

fn hash_to_uuid(hash: &[u8], input: &str) -> String {
    if input == "00000000-0000-0000-0000-000000000000" {
        return input.to_owned();
    }
    if input.eq_ignore_ascii_case("ffffffff-ffff-ffff-ffff-ffffffffffff") {
        return input.to_owned();
    }

    let original_version_byte = u8::from_str_radix(&input[14..16], 16).unwrap();
    let original_variant_byte = u8::from_str_radix(&input[19..21], 16).unwrap();
    let variant_mask = match original_variant_byte {
        0x00..=0x7f => 0x80,
        0x80..=0xbf => 0xc0,
        _ => 0xe0,
    };

    let mut uuid_bytes = [0; 16];
    uuid_bytes.copy_from_slice(&hash[..16]);
    uuid_bytes[6] = (uuid_bytes[6] & 0x0f) | (original_version_byte & 0xf0);
    uuid_bytes[8] = (uuid_bytes[8] & !variant_mask) | (original_variant_byte & variant_mask);

    let encoded = hex::encode(uuid_bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &encoded[..8],
        &encoded[8..12],
        &encoded[12..16],
        &encoded[16..20],
        &encoded[20..],
    )
}

pub(crate) fn hash_to_syllables(hash: &[u8], len: usize) -> String {
    let mut out = String::new();
    for &b in hash {
        out.push_str(SYLLABLES[b as usize].trim());
    }
    if out.len() >= len {
        out.truncate(len);
    } else {
        while out.len() < len {
            for &b in hash {
                out.push_str(SYLLABLES[b as usize].trim());
                if out.len() >= len {
                    break;
                }
            }
        }
        out.truncate(len);
    }
    out
}

fn hash_to_syllable_vec(hash: &[u8], count: usize) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(count);
    let mut iter = hash.iter().cycle();
    for _ in 0..count {
        if let Some(&b) = iter.next() {
            out.push(SYLLABLES[b as usize]);
        }
    }
    out
}

pub(crate) fn hash_to_snake_case(word: &str, hash: &[u8]) -> String {
    let leading = word.chars().take_while(|&c| c == '_').count();
    let trailing = word.chars().rev().take_while(|&c| c == '_').count();

    let letters: String = word.chars().filter(|&c| c != '_').collect();
    let syllable_count = rough_english_syllables(&letters).len();
    // Ensure at least 2 syllables so we get at least one underscore in output
    let actual_syllable_count = syllable_count.max(2);
    let syllables = hash_to_syllable_vec(hash, actual_syllable_count);

    let mut parts = Vec::new();
    let mut i = 0;
    while i < syllables.len() {
        let mut part = String::new();
        part.push_str(syllables[i].trim());
        if i + 1 < syllables.len() {
            part.push_str(syllables[i + 1].trim());
        }
        parts.push(part);
        i += 2;
    }

    // Ensure at least 2 parts so we always have an underscore
    if parts.len() == 1 {
        let single = parts.remove(0);
        let mid = single.len() / 2;
        if mid > 0 {
            parts.push(single[..mid].to_string());
            parts.push(single[mid..].to_string());
        } else {
            // Fallback: use hash to generate a second part
            let extra = hash_to_syllable_vec(&hash[16..], 1);
            parts.push(single);
            parts.push(extra[0].trim().to_string());
        }
    }

    let core = parts.join("_");

    let mut out = String::new();
    out.extend(std::iter::repeat_n('_', leading));
    out.push_str(&core);
    out.extend(std::iter::repeat_n('_', trailing));
    out
}

pub(crate) fn hash_to_base32_lowercase(hash: &[u8], len: usize) -> String {
    let encoded = BASE32_NOPAD.encode(hash).to_lowercase();
    if encoded.len() >= len {
        encoded[..len].to_string()
    } else {
        let mut out = String::with_capacity(len);
        let mut iter = encoded.chars().cycle();
        while out.len() < len {
            if let Some(ch) = iter.next() {
                out.push(ch);
            }
        }
        out
    }
}

pub(crate) fn hash_to_base32_uppercase(hash: &[u8], len: usize) -> String {
    let encoded = BASE32_NOPAD.encode(hash).to_uppercase();
    if encoded.len() >= len {
        encoded[..len].to_string()
    } else {
        let mut out = String::with_capacity(len);
        let mut iter = encoded.chars().cycle();
        while out.len() < len {
            if let Some(ch) = iter.next() {
                out.push(ch);
            }
        }
        out
    }
}

/// Converts a hash into a realistic-looking email address using syllables + hex digits.
/// Format: syllables+hex@syllables+hex.tld
pub(crate) fn hash_to_email(hash: &[u8]) -> String {
    let hash_len = hash.len();

    // Local part: syllables (5 chars) + hex digits (2 chars)
    let local_syllables = hash_to_syllables(&hash[0..8], 5);
    let local_hex = format!("{:02x}", hash[8]);
    let local_part = format!("{}{}", local_syllables, local_hex);

    // Domain part: syllables (6 chars) + hex digits (2 chars)
    let domain_syllables = hash_to_syllables(&hash[10..18], 6);
    let domain_hex = format!("{:02x}", hash[18]);
    let domain_part = format!("{}{}", domain_syllables, domain_hex);

    // TLD: choose from common TLDs using last byte
    let tld_index = hash[hash_len - 1] as usize % COMMON_TLDS.len();
    let tld = COMMON_TLDS[tld_index];

    format!("{}@{}.{}", local_part, domain_part, tld)
}

fn bytes_to_syllables(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        out.push_str(SYLLABLES[b as usize]);
    }
    out
}

fn count_syllables(text: &str) -> Vec<(String, usize)> {
    let mut freq: HashMap<String, usize> = HashMap::new();
    for mat in WORD_RE.find_iter(text) {
        let word = mat.as_str().to_lowercase();
        for syl in rough_english_syllables(&word) {
            *freq.entry(syl).or_insert(0) += 1;
        }
    }
    let mut items: Vec<(String, usize)> = freq.into_iter().collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

fn default_mode() -> io::Result<()> {
    let stdin = io::stdin();
    let reader = stdin.lock();
    let stream = Deserializer::from_reader(reader).into_iter::<Value>();
    let stdout = io::stdout();
    let handle = stdout.lock();
    let mut writer = io::BufWriter::new(handle);

    for value in stream {
        match value {
            Ok(mut val) => {
                hash_strings(&mut val);
                serde_json::to_writer_pretty(&mut writer, &val)?;
                writer.write_all(b"\n")?;
            }
            Err(e) => {
                eprintln!("Error parsing JSON: {}", e);
            }
        }
    }
    Ok(())
}

/// Obfuscates JSON input bytes and returns formatted output bytes.
/// Stops at the first invalid JSON fragment; later values are dropped without error.
pub fn obfuscate_json_bytes(input: &[u8]) -> io::Result<Vec<u8>> {
    let stream = Deserializer::from_slice(input).into_iter::<Value>();
    let mut output = Vec::new();

    for mut json_value in stream.flatten() {
        hash_strings(&mut json_value);
        serde_json::to_writer_pretty(&mut output, &json_value)?;
        output.write_all(b"\n")?;
    }

    Ok(output)
}

fn humanise() -> io::Result<()> {
    let mut buf = Vec::new();
    io::stdin().read_to_end(&mut buf)?;
    let s = String::from_utf8_lossy(&buf);
    let trimmed: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = if !trimmed.is_empty()
        && trimmed.len().is_multiple_of(2)
        && trimmed.chars().all(|c| c.is_ascii_hexdigit())
    {
        hex::decode(&trimmed).unwrap_or(buf)
    } else {
        buf
    };
    let humanised = bytes_to_syllables(&bytes);
    println!("{}", humanised);
    Ok(())
}

fn syllable_frequency() -> io::Result<()> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let vowels = "aeiouyAEIOUY";
    for (syl, count) in count_syllables(&input) {
        if !syl.chars().any(|c| vowels.contains(c)) {
            continue;
        }
        println!("{} {} {}", count, syl.len(), syl);
    }
    Ok(())
}

pub fn run() -> io::Result<()> {
    let mut args = std::env::args();
    let _ = args.next();
    match args.next().as_deref() {
        Some("humanise") => humanise(),
        Some("syllable-frequency") => syllable_frequency(),
        _ => default_mode(),
    }
}

#[cfg(test)]
mod cucumber_tests;

#[cfg(test)]
#[allow(non_snake_case, reason = "BDD test names use double underscores")]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use serde_json::json;
    use std::collections::BTreeSet;

    include!("../tests/well_known_inputs.rs");

    const TEST_SAMPLE: &str = r#"
        [
          {
            "id": "ehatv5afkscpijfhcdiwk2vgk5",
            "title": "Title",
            "lower case word": "lowercaseword",
            "version": 1,
            "vault": {
              "id": "ymmcavajzclbbyvnn6pmghw52n",
              "name": "Vaultname"
            },
            "category": "LOGIN",
            "last_edited_by": "LIS57PQOMZYK6YIAH6DN35JBCR",
            "created_at": "2025-05-07T11:58:32Z",
            "updated_at": "2025-05-07T11:58:32Z",
            "additional_information": "—",
            "urls": [
              {
                "label": "website",
                "primary": true,
                "href": "https://example.com/accounts/6d407c4c7578c31bdbe1dce529476c1a/signInPassword"
              }
            ]
          }
        ]"#;

    fn reset_date_baselines() {
        set_date_baselines(Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap());
    }

    #[test]
    fn test_bytes_to_syllables_simple() {
        let result = bytes_to_syllables(&[0x00, 0xff, 0x10]);
        assert_eq!(
            result,
            format!("{}{}{}", SYLLABLES[0], SYLLABLES[255], SYLLABLES[16])
        );
    }

    #[test]
    fn test_hex_input() {
        let input = b"0a0b";
        let s = String::from_utf8_lossy(input);
        let trimmed: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes =
            if trimmed.len().is_multiple_of(2) && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
                hex::decode(&trimmed).unwrap()
            } else {
                input.to_vec()
            };
        assert_eq!(bytes, vec![0x0a, 0x0b]);
        assert_eq!(
            bytes_to_syllables(&bytes),
            format!("{}{}", SYLLABLES[0x0a], SYLLABLES[0x0b])
        );
    }

    #[test]
    fn test_count_syllables_basic() {
        let result = count_syllables("Rust is amazing");
        let expected = vec![
            ("am".to_string(), 1),
            ("az".to_string(), 1),
            ("ing".to_string(), 1),
            ("is".to_string(), 1),
            ("rust".to_string(), 1),
        ];
        assert_eq!(result, expected);
    }

    #[test]
    fn test_count_syllables_repeated() {
        let result = count_syllables("Hello world! Hello.");
        let expected = vec![
            ("hell".to_string(), 2),
            ("o".to_string(), 2),
            ("world".to_string(), 1),
        ];
        assert_eq!(result, expected);
    }

    #[test]
    fn test_obfuscate_json__when_values_are_http_urls__should_preserve_request_structure() {
        let input = br#"{"urls":[
            "HTTPS://alice:s%40cret@api.example.com:443/team//north%2Fsouth/?token=private&token=private&empty=&keyless-token#hidden",
            "http://example.com/a%2Fb?%6eame=drop=drop&&empty=&flag&again=drop#",
            "https://[2001:db8::1]:8080/%2e%2e/drop",
            "https://example.com?#",
            "https://example.com"
        ]}"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!({"urls": [
                "HTTPS://5816cba2bad10c6e:e036a68042f46435@a8c2d0ab621ec946.invalid:443/ea517deaf510ba1f//11e97479bec4a441/?703589dc1701e440=f246e7bebae60068&703589dc1701e440=f246e7bebae60068&a96e2ce916beb9cd=&480e45eeaefa9bcd#8536e5541402ab39",
                "http://d4b6aecf6db6b60b.invalid/88e5fe2c480add95?155a12b1e935d94c=fbb31c834fd56a88&&7155ab6cffe35c5c=&2715e6249f3db441&f3fccfb7046d3356=f604d54f266c8da8#",
                "https://3a6082129a064879.invalid:8080/d3122765a4ef9b82/5242eb535d9ff897",
                "https://3e9710c04e5bfd8f.invalid?#",
                "https://1181f688e681fbe9.invalid"
            ]}),
        );
    }

    #[test]
    fn test_obfuscate_json__when_query_fields_have_names__should_mask_names_and_values() {
        let input =
            br#""https://example.com/?account%2Did=alice&&account%2Did=bob&empty=&=orphan&flag&=""#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!("https://815666310f375e1b.invalid/?c1c53aed8373bfe3=dcc9999840443f5b&&c1c53aed8373bfe3=54934ffecbfd44eb&5a4ae8c5b349979a=&=ae94b44eb5378053&3f598cb719ed552e&="),
        );
    }

    #[test]
    fn test_obfuscate_json__when_urls_share_query_values__should_mask_using_full_url() {
        let input = br#"["https://example.com/a?token=private","https://example.com/b?token=private","https://example.com/a?token=private"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "https://f500f8ad114bbfe0.invalid/170e4e4fe7f4366f?9eb76cb7cf68f67a=f75db284a1a87078",
                "https://3e3ef2fa1f58a0c6.invalid/bf9681d4777caa0d?76dc739f1058760a=0ccc90db67722d01",
                "https://f500f8ad114bbfe0.invalid/170e4e4fe7f4366f?9eb76cb7cf68f67a=f75db284a1a87078"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_url_like_values_are_unsupported__should_keep_fallback() {
        let input = br#"[
            "https:///path", "https://example.com:99999/a", "https://example.com/%zz",
            "https://[wrong]/", "https://example.com/has space", "//example.com/a",
            "https://example.com/a\\b", "ftp://example.com/a", "https://user@@example.com/a"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "415020adc225",
                "c8524f508d43304a48caa2af71",
                "062d767b4e9b97f0328bd7",
                "f5e86ceadbfab95e",
                "bdb0a32e71a5e3e544ae2f38a243",
                "b90412d3f777d4",
                "78a4cdb79b01b04d46eba6",
                "9f0d05a9f31a6dd3bb",
                "e7c7a413a81c733d02f6ea6991"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_values_are_ip_addresses__should_preserve_address_family() {
        let input = br#"{"addresses":["192.0.2.1","2001:db8::1","::ffff:192.0.2.1","0.0.0.0","::","192.0.2.1"]}"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!({"addresses": [
                "192.0.2.146",
                "2001:db8:dfe4:5c80:a11a:ccd2:23a1:dc65",
                "2001:db8:50d6:b60d:5123:a34b:6249:6d0e",
                "203.0.113.81",
                "2001:db8:eef3:4f44:ce9:5869:ac78:185c",
                "192.0.2.146"
            ]}),
        );
    }

    #[test]
    fn test_obfuscate_json__when_ip_like_values_are_not_standalone_addresses__should_keep_other_classifiers(
    ) {
        let input = br#"[
            "256.0.2.1", "192.0.2.1:443", "[2001:db8::1]", "fe80::1%eth0",
            "192.0.2.0/24", "https://192.0.2.1", "192.00.2.1"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "60affd13",
                "736637fcec5c",
                "ec650cdb662b",
                "f22d780abdca",
                "2a879500c174",
                "https://d6aaaadfeed32b89.invalid",
                "e4da2873c7"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_values_are_dotted_hostnames__should_mask_labels_under_invalid() {
        let input = br#"["edge-01.EXAMPLE.net.","example.com","app.example.co.uk","example.com","xn--bcher-kva.example"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "evacefw.ovursma.invalid.",
                "faowner.invalid",
                "asw.olcomfo.ma.invalid",
                "faowner.invalid",
                "altheardumpei.invalid"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_hostname_exceeds_limit_after_masking__should_use_compact_hostname()
    {
        let input = concat!(
            "\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.",
            "ccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc.",
            "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.io.\"",
        );
        let output = obfuscate_json_bytes(input.as_bytes()).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!("ifivictwouutevdo.invalid."),
        );
    }

    #[test]
    fn test_obfuscate_json__when_values_are_not_dotted_hostnames__should_keep_fallback() {
        let input = br#"["bad..example.com","-bad.example.com","a.123","server.local\n"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "b5c7de828ec6f302",
                "2f99abd77be5848d",
                "2a38",
                "38a0bba60f98"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_values_are_prefixed_hex__should_preserve_prefix_width_and_case() {
        let input = br#"["0x00ab","0X00AB","0xABC","0xDeAd","0x0","0X0","0x00ab"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!(["0xfe62", "0X1693", "0x07D", "0x970c", "0x1", "0XE", "0xfe62"]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_hex_prefix_or_digits_are_invalid__should_keep_existing_dispatch() {
        let input = br#"["0x","0x12q","0X+AB","0x00ab\n","BEEF","face","1234"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!(["f9", "a8c0", "30eb", "5e1ebb", "ABLA", "enso", "7cb0"]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_values_are_hyphenated_uuids__should_preserve_uuid_fields() {
        let input = br#"{
            "ids": [
                "550e8400-e29b-41d4-a716-446655440000",
                "018F0E43-1523-7D9C-B5a7-ba915572c907",
                "550e8400-e29b-41d4-d716-446655440000",
                "550e8400-e29b-41d4-2716-446655440000",
                "550e8400-e29b-41d4-f716-446655440000",
                "550e8400-e29b-41d4-a716-446655440000"
            ]
        }"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!({"ids": [
                "7533fbe7-b000-49ec-9b91-e2cc069136d4",
                "44ed3fa7-3c2b-7aa3-b74e-9b3642040481",
                "0df8ae18-5734-4c6a-c794-73242f4ef057",
                "74e635fe-6849-4c48-2101-4207c1d5f7c5",
                "51c84a81-7c1d-4c5e-f9b5-df36de7c61bd",
                "7533fbe7-b000-49ec-9b91-e2cc069136d4"
            ]}),
        );
    }

    #[test]
    fn test_obfuscate_json__when_uuids_are_nil_or_max__should_preserve_sentinels() {
        let input =
            br#"["00000000-0000-0000-0000-000000000000","FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "00000000-0000-0000-0000-000000000000",
                "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_uuid_syntax_is_invalid__should_keep_hex_fallback() {
        let input = br#"[
            "550e8400-e29b-41d4-a716-44665544000g",
            "550e8400e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440000\n",
            "550e8400-e29b-4\u00e94-a716-446655440000",
            "not-a-uuid"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "f792e85502729aa98eea8196d07585a75396",
                "e09b1ec4d3e90ea4040dcd032ac20cae4e",
                "cfa7db10946d4f6ce99a59a3b1054761c380",
                "212125c4c688374945d2843e73a94496d368",
                "7addc31b3b"
            ]),
        );
    }

    #[test]
    fn test_hash_strings_simple() {
        let mut value = json!({
            "a": "test",
            "b": ["x", 1],
            "c": {"d": "y"},
            "snake": "snake_case",
            "cap": "Word",
            "u": "UPPER",
            "b32u": "MFRGGZDFMZTWQ2LKNNWG23TP",
        });
        hash_strings(&mut value);
        // Verify format preservation rather than exact hash values
        assert!(is_alpha_word(value["a"].as_str().unwrap()));
        assert_eq!(value["a"].as_str().unwrap().len(), 4);
        assert!(is_alpha_word(value["b"][0].as_str().unwrap()));
        assert_eq!(value["b"][0].as_str().unwrap().len(), 1);
        assert_eq!(value["b"][1], json!(1));
        assert!(is_alpha_word(value["c"]["d"].as_str().unwrap()));
        assert_eq!(value["c"]["d"].as_str().unwrap().len(), 1);
        assert!(is_capitalized_word(value["cap"].as_str().unwrap()));
        assert_eq!(value["cap"].as_str().unwrap().len(), 4);
        assert!(is_snake_case_word(value["snake"].as_str().unwrap()));
        assert!(is_uppercase_word(value["u"].as_str().unwrap()));
        assert_eq!(value["u"].as_str().unwrap().len(), 5);
        assert!(is_base32_uppercase(value["b32u"].as_str().unwrap()));
        assert_eq!(value["b32u"].as_str().unwrap().len(), 24);
    }

    #[test]
    fn test_is_alpha_word_cases() {
        assert!(!is_alpha_word("Word"));
        assert!(is_alpha_word("word"));
        assert!(!is_alpha_word("wo_rd"));
        assert!(!is_alpha_word("wo-rd"));
        assert!(!is_alpha_word("WORD"));
    }

    #[test]
    fn test_hash_strings_test_sample() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        set_date_baselines(Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap());
        let test_sample: Value =
            serde_json::from_str(TEST_SAMPLE).expect("Failed to parse TEST_SAMPLE");
        let mut hashed_sample = test_sample.clone();
        hash_strings(&mut hashed_sample);

        let obj = hashed_sample.as_array().unwrap()[0].as_object().unwrap();

        // Verify format preservation for each field
        let category = obj.get("category").unwrap().as_str().unwrap();
        assert!(is_uppercase_word(category), "category should be uppercase");
        assert_eq!(category.len(), 5);

        let id = obj.get("id").unwrap().as_str().unwrap();
        assert!(is_base32_lowercase(id), "id should be base32 lowercase");

        let last_edited_by = obj.get("last_edited_by").unwrap().as_str().unwrap();
        assert!(
            is_base32_uppercase(last_edited_by),
            "last_edited_by should be base32 uppercase"
        );

        let lower_case_word = obj.get("lower case word").unwrap().as_str().unwrap();
        assert!(
            is_alpha_word(lower_case_word),
            "lower case word should be alpha"
        );

        let title = obj.get("title").unwrap().as_str().unwrap();
        assert!(is_capitalized_word(title), "title should be capitalized");

        let created = obj.get("created_at").unwrap().as_str().unwrap();
        let updated = obj.get("updated_at").unwrap().as_str().unwrap();
        assert!(
            to_datetime(created).is_some(),
            "created_at should be valid datetime"
        );
        assert!(
            to_datetime(updated).is_some(),
            "updated_at should be valid datetime"
        );
        assert_eq!(created, updated);

        let urls = obj.get("urls").unwrap().as_array().unwrap();
        let url_obj = urls[0].as_object().unwrap();
        let label = url_obj.get("label").unwrap().as_str().unwrap();
        assert!(is_alpha_word(label), "label should be alpha word");

        let vault = obj.get("vault").unwrap().as_object().unwrap();
        let vault_id = vault.get("id").unwrap().as_str().unwrap();
        assert!(
            is_base32_lowercase(vault_id),
            "vault id should be base32 lowercase"
        );
        let vault_name = vault.get("name").unwrap().as_str().unwrap();
        assert!(
            is_capitalized_word(vault_name),
            "vault name should be capitalized"
        );
    }

    #[test]
    fn test_is_alpha_word_examples() {
        assert!(is_alpha_word("lowercase"));
        assert!(!is_alpha_word("lower_case"));
        assert!(!is_alpha_word("Lowercase"));
        assert!(!is_alpha_word("lower-case"));
        assert!(!is_alpha_word("LOWERCASE"));
    }

    #[test]
    fn test_is_uppercase_word_examples() {
        assert!(is_uppercase_word("UPPERCASE"));
        assert!(!is_uppercase_word("UPPER_CASE"));
        assert!(!is_uppercase_word("UPPER CASE"));
        assert!(!is_uppercase_word("UPPER-CASE"));
        assert!(!is_uppercase_word("UPPERCASe"));
    }

    #[test]
    fn test_is_capitalized_word_examples() {
        assert!(is_capitalized_word("Test"));
        assert!(!is_capitalized_word("test"));
        assert!(!is_capitalized_word("tEST"));
        assert!(!is_capitalized_word("Test Test"));
    }

    #[test]
    fn test_is_snake_case_word_examples() {
        assert!(is_snake_case_word("snake_case"));
        assert!(!is_snake_case_word("snakecase"));
        assert!(!is_snake_case_word("Snake_Case"));
        assert!(!is_snake_case_word("snake-case"));
        assert!(!is_snake_case_word("snake case"));
        assert!(!is_snake_case_word(""));
    }

    #[test]
    fn test_is_base32_lowercase_examples() {
        assert!(is_base32_lowercase("mfrggzdfmztwq2lknnwg23tp"));
        assert!(!is_base32_lowercase("MFRGGZDFMZTWQ2LKNNWG23TP"));
        assert!(!is_base32_lowercase("mfrggzdfmztwq2lk"));
        assert!(!is_base32_lowercase("mfrggzdfmztwq2lk!!"));
    }

    #[test]
    fn test_obfuscate_base32_lowercase_preserves_class() {
        let value = "mfrggzdfmztwq2lknnwg23tp";
        let hash = shake256_hash(value.as_bytes(), value.len().max(32));
        let obfuscated = hash_to_base32_lowercase(&hash, value.len());
        assert!(is_base32_lowercase(&obfuscated));
        assert_eq!(obfuscated.len(), value.len());
    }

    #[test]
    fn test_is_base32_uppercase_examples() {
        assert!(is_base32_uppercase("MFRGGZDFMZTWQ2LKNNWG23TP"));
        assert!(!is_base32_uppercase("mfrggzdfmztwq2lknnwg23tp"));
        assert!(!is_base32_uppercase("MFRGGZDFMZTWQ2LK!!"));
    }

    #[test]
    fn test_obfuscate_base32_uppercase_preserves_class() {
        let value = "MFRGGZDFMZTWQ2LKNNWG23TP";
        let hash = shake256_hash(value.as_bytes(), value.len().max(32));
        let obfuscated = hash_to_base32_uppercase(&hash, value.len());
        assert!(is_base32_uppercase(&obfuscated));
        assert!(!is_base32_lowercase(&obfuscated));
        assert_eq!(obfuscated.len(), value.len());
    }

    #[test]
    fn test_well_known_inputs_detection() {
        for example in WELL_KNOWN_INPUTS {
            let mut detected = BTreeSet::new();
            if is_alpha_word(example.input) {
                detected.insert("alpha_word");
            }
            if is_uppercase_word(example.input) {
                detected.insert("uppercase_word");
            }
            if is_capitalized_word(example.input) {
                detected.insert("capitalized_word");
            }
            if is_snake_case_word(example.input) {
                detected.insert("snake_case_word");
            }
            if to_datetime(example.input).is_some() {
                detected.insert("datetime");
            }
            if is_base32_lowercase(example.input) {
                detected.insert("base32_lowercase");
            }
            if is_base32_uppercase(example.input) {
                detected.insert("base32_uppercase");
            }
            if is_uuid(example.input) {
                detected.insert("uuid");
            }
            if is_prefixed_hex(example.input) {
                detected.insert("prefixed_hex");
            }
            if classifiers::is_http_url(example.input) {
                detected.insert("http_url");
            }
            if classifiers::is_ip_address(example.input) {
                detected.insert("ip_address");
            }
            if is_fqdn(example.input) {
                detected.insert("fqdn");
            }
            let expected: BTreeSet<&str> = example.detectors.iter().copied().collect();
            assert_eq!(detected, expected, "mismatch for input: {}", example.input);
        }
    }

    #[test]
    fn test_well_known_inputs_obfuscation() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();
        for example in WELL_KNOWN_INPUTS {
            let input_len = example.input.len();
            let hash = shake256_hash(example.input.as_bytes(), input_len.max(32));
            for &name in example.detectors {
                let obfuscated = match name {
                    "alpha_word" => hash_to_syllables(&hash, input_len),
                    "uppercase_word" => hash_to_syllables(&hash, input_len).to_ascii_uppercase(),
                    "capitalized_word" => {
                        let hashed = hash_to_syllables(&hash, input_len);
                        if hashed.is_empty() {
                            hashed
                        } else {
                            let mut chars = hashed.chars();
                            let first = chars.next().unwrap().to_ascii_uppercase();
                            let mut out = String::new();
                            out.push(first);
                            out.extend(chars);
                            out
                        }
                    }
                    "snake_case_word" => hash_to_snake_case(example.input, &hash),
                    "datetime" => {
                        if let Some((datetime, format)) = to_datetime(example.input) {
                            obfuscate_datetime(datetime, format).expect("shift sample datetime")
                        } else {
                            panic!("Failed to parse datetime: {}", example.input);
                        }
                    }
                    "base32_lowercase" => hash_to_base32_lowercase(&hash, input_len),
                    "base32_uppercase" => hash_to_base32_uppercase(&hash, input_len),
                    "uuid" => hash_to_uuid(&hash, example.input),
                    "prefixed_hex" => hash_to_prefixed_hex(&hash, example.input),
                    "http_url" => obfuscate_http_url(parse_http_url(example.input).unwrap()),
                    "ip_address" => hash_to_ip_address(&hash, example.input.parse().unwrap()),
                    "fqdn" => hash_to_fqdn(&hash, example.input),
                    _ => continue,
                };
                let valid = match name {
                    "alpha_word" => is_alpha_word(&obfuscated),
                    "uppercase_word" => is_uppercase_word(&obfuscated),
                    "capitalized_word" => is_capitalized_word(&obfuscated),
                    "snake_case_word" => is_snake_case_word(&obfuscated),
                    "datetime" => to_datetime(&obfuscated).is_some(),
                    "base32_lowercase" => is_base32_lowercase(&obfuscated),
                    "base32_uppercase" => is_base32_uppercase(&obfuscated),
                    "uuid" => is_uuid(&obfuscated),
                    "prefixed_hex" => is_prefixed_hex(&obfuscated),
                    "http_url" => classifiers::is_http_url(&obfuscated),
                    "ip_address" => classifiers::is_ip_address(&obfuscated),
                    "fqdn" => is_fqdn(&obfuscated),
                    _ => false,
                };
                assert!(valid, "{} obfuscation failed for {}", name, example.input);
            }
        }
    }

    #[test]
    fn test_to_datetime_when_z_format_should_return_datetime_and_format() {
        let (datetime, format) = to_datetime("2022-05-16T22:39:20Z").expect("should parse");
        assert_eq!(format, "%Y-%m-%dT%H:%M:%SZ");
        assert_eq!(datetime.to_rfc3339(), "2022-05-16T22:39:20+00:00");
    }

    #[test]
    fn test_to_datetime_when_offset_format_should_return_datetime_and_format() {
        let (datetime, format) = to_datetime("2025-10-02 17:41:16+00:00").expect("should parse");
        assert_eq!(format, "%Y-%m-%d %H:%M:%S%:z");
        assert_eq!(
            datetime.format(format).to_string(),
            "2025-10-02 17:41:16+00:00"
        );
    }

    #[test]
    fn test_to_datetime_when_offset_format_without_colon_should_return_datetime_and_format() {
        let (datetime, format) = to_datetime("2026-01-25 14:30:00-0500").expect("should parse");
        assert_eq!(format, "%Y-%m-%d %H:%M:%S%z");
        assert_eq!(
            datetime.format(format).to_string(),
            "2026-01-25 14:30:00-0500"
        );
    }

    #[test]
    fn test_to_datetime_when_microseconds_format_should_return_datetime_and_format() {
        let (datetime, format) =
            to_datetime("2025-12-29 13:18:43.470684+00:00").expect("should parse");
        assert_eq!(format, "%Y-%m-%d %H:%M:%S%.6f%:z");
        assert_eq!(
            datetime.format(format).to_string(),
            "2025-12-29 13:18:43.470684+00:00"
        );
    }

    #[test]
    fn test_to_datetime_when_t_z_milliseconds_format_should_return_datetime_and_format() {
        let (datetime, format) = to_datetime("2025-12-29T13:18:43.470Z").expect("should parse");
        assert_eq!(format, "%Y-%m-%dT%H:%M:%S%.3fZ");
        assert_eq!(
            datetime.format(format).to_string(),
            "2025-12-29T13:18:43.470Z"
        );
    }

    #[test]
    fn test_to_datetime_when_invalid_should_return_none() {
        assert_eq!(to_datetime("2022-05-16"), None);
        assert_eq!(to_datetime("not-a-date"), None);
        assert_eq!(to_datetime("2022-05-16T22:39:20+02:00"), None);
    }

    #[test]
    fn test_obfuscate_json__when_timestamps_straddle_baseline__should_preserve_chronology() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let input = br#"[
            "2025-01-01T00:00:00Z",
            "2025-01-01 19:00:00-05:00",
            "2024-12-31T00:00:00.000Z"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "2000-01-01T00:00:00Z",
                "2000-01-01 19:00:00-05:00",
                "1999-12-31T00:00:00.000Z"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_timestamps_mix_precision__should_preserve_chronology() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let input = br#"[
            "2025-01-01T00:00:00.900Z",
            "2025-01-01T00:00:00.950Z",
            "2025-01-01T00:00:01Z"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "2000-01-01T00:00:00.900Z",
                "2000-01-01T00:00:00.950Z",
                "2000-01-01T00:00:01Z"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_json__when_timestamp_shift_overflows__should_hash_outlier() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let input = br#"[
            "-262000-01-01 00:00:00+00:00",
            "2025-01-01 00:00:00+00:00",
            "-262000-01-02 00:00:00+00:00"
        ]"#;
        let output = obfuscate_json_bytes(input).unwrap();

        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!([
                "2000-01-01 00:00:00+00:00",
                "556bbf31a9acf97aa9bd8ab1",
                "2000-01-02 00:00:00+00:00"
            ]),
        );
    }

    #[test]
    fn test_obfuscate_datetime_when_offset_format_should_preserve_offset() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let (datetime1, format1) = to_datetime("2025-10-02 17:41:16+00:00").unwrap();
        let obfuscated1 = obfuscate_datetime(datetime1, format1);
        assert_eq!(obfuscated1.as_deref(), Some("2000-01-01 00:00:00+00:00"));

        reset_date_baselines();
        let (datetime2, format2) = to_datetime("2025-10-02 17:41:16-05:00").unwrap();
        let obfuscated2 = obfuscate_datetime(datetime2, format2);
        assert_eq!(obfuscated2.as_deref(), Some("1999-12-31 19:00:00-05:00"));
    }

    #[test]
    fn test_obfuscate_datetime_when_microseconds_format_should_preserve_precision() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let (datetime, format) = to_datetime("2025-12-29 13:18:43.470684+00:00").unwrap();
        let obfuscated = obfuscate_datetime(datetime, format);

        assert_eq!(
            obfuscated.as_deref(),
            Some("2000-01-01 00:00:00.470684+00:00")
        );
    }

    #[test]
    fn test_obfuscate_datetime_when_t_z_milliseconds_format_should_preserve_format() {
        let _guard = DATE_TEST_GUARD.lock().unwrap();
        reset_date_baselines();

        let (datetime, format) = to_datetime("2025-12-29T13:18:43.470Z").unwrap();
        let obfuscated = obfuscate_datetime(datetime, format);

        assert_eq!(obfuscated.as_deref(), Some("2000-01-01T00:00:00.470Z"));
    }
}
