[![Crates.io](https://img.shields.io/crates/v/pipefog.svg)](https://crates.io/crates/pipefog)
[![Dependabot Alerts](https://img.shields.io/github/dependabot/alerts/renatgalimov/pipefog)](https://github.com/renatgalimov/pipefog/security/dependabot)
[![Rust Tests](https://github.com/renatgalimov/pipefog/actions/workflows/tests.yml/badge.svg)](https://github.com/renatgalimov/pipefog/actions/workflows/tests.yml)
[![Lint](https://github.com/renatgalimov/pipefog/actions/workflows/lint.yml/badge.svg)](https://github.com/renatgalimov/pipefog/actions/workflows/lint.yml)
[![Coverage](https://github.com/renatgalimov/pipefog/actions/workflows/coverage.yml/badge.svg)](https://github.com/renatgalimov/pipefog/actions/workflows/coverage.yml)
----

<img width="1280" height="640" alt="pipefog-social" src="https://github.com/user-attachments/assets/a210fa94-fe76-49c3-9b14-7d21bd2c4281" />

# pipefog

**pipefog** – Stream‑structured data obfuscator for JSON/YAML.

🔒 Mask your sensitive data while preserving format and structure. Designed for CLI pipelines and integration with tools like `jq` and `yq`.

---

## 🚀 Example Usage

```bash
cat secrets.json | jq . | pipefog | jq .
```

## ✨ Features

- 🔐 Deterministic obfuscation – Repeated JSON string values other than datetimes receive the same replacement. JSON object keys are not rewritten.
- 🏷️ Shape-preserving – Keeps field order, numeric values, and categories untouched.
- 📏 Length-preserving – Output matches input length by default, at the cost of reduced entropy.
- 🧩 Supports JSON and YAML – Auto-detects format or allow override with --format.
- 🛠️ Composable CLI – Works seamlessly in pipelines with jq, yq, and other Unix tools.
- 🗓️ Datetime obfuscation – Shifts dates relative to runtime baselines while preserving format.

`pipefog` detects datetimes in several common ISO 8601-style forms, including:
- `YYYY-MM-DDTHH:MM:SSZ` (Zulu)
- `YYYY-MM-DDTHH:MM:SS.sssZ` and `YYYY-MM-DDTHH:MM:SS.ssssssZ`
- `YYYY-MM-DD HH:MM:SS±HH:MM` (space + offset)
- `YYYY-MM-DD HH:MM:SS±HHMM` (space + offset, no colon)
- `YYYY-MM-DD HH:MM:SS.ssssss±HH:MM` (space + offset + microseconds)
- `YYYY-MM-DDTHH:MM:SS.ssssss±HHMM` (T + offset + microseconds)

A random baseline between 1970-01-01 and the current date is chosen at startup. The first
encountered datetime sets an original baseline. Pipefog applies the same
whole-second shift to every datetime, preserving order, fractional seconds,
and timezone offsets. A timestamp that would exceed the supported date range
uses the hex hash fallback instead.

In JSON string values, Pipefog rewrites hyphenated UUIDs to lowercase UUIDs while
preserving their version and variant bits. For example,
`550e8400-e29b-41d4-a716-446655440000` becomes `7533fbe7-b000-49ec-9b91-e2cc069136d4`.
Nil and Max UUIDs are left unchanged. Pipefog hashes the original text without a
key, so identical strings are linkable and different letter casing can yield
different replacements for the same UUID. Embedded timestamps and sort order
are not preserved.

Hex literals in JSON strings keep their `0x` or `0X` prefix and digit count.
Uppercase or lowercase letters keep their case; mixed-case digits become lowercase.
For numeric-only literals, the prefix determines letter case. Bare hex strings
still follow the existing classifiers.

Standalone ASCII HTTP and HTTPS URLs keep the scheme, port, path slashes, and
the query's `&` separators, `=` separators, and empty fields. Pipefog masks the
host under `.invalid` and hashes credentials, path segments, query parameter
names and values, bare query fields, and the fragment. Replacements derive from
a hash of the complete URL; within one URL, repeated component text gets the
same replacement. Unrecognized URLs use the existing fallback.

Standalone IPv4 and IPv6 strings keep their address family. Replacements use
only documentation ranges: `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24`,
and `2001:db8::/32`. Different inputs can produce the same IPv4 replacement;
do not use masked addresses as unique identifiers or real destinations. URL
hosts, addresses with ports or zone IDs, and subnet notation are not matched
as standalone addresses.

Standalone dotted ASCII hostnames with an alphabetic suffix of at least two
letters are masked under `.invalid`. Pipefog keeps the number and lengths of
labels before the suffix and preserves a trailing root dot. If the new suffix
would make the name too long, it uses one masked label under `.invalid` instead.
This is a shape check, not a DNS lookup: a dotted filename can match too.

## Development

With Rust's `rustfmt` and `clippy` components installed, enable the Git hook
using pre-commit 4.5.1 in your Python environment:

```bash
pre-commit install
pre-commit run --all-files
```

## Performance

<!-- perf-begin -->
Benchmark input: `tests/perf_sample.json` (200 iterations).

| Version | Total time (ms) |
| --- | ---: |
| (pending) | 0.00 |
| (pending) | 0.00 |
| Change | 0.00% |

Last updated: 1970-01-01 00:00 UTC
<!-- perf-end -->

## 🏗️ Architecture

This project documents its system architecture using Mermaid diagrams, which GitHub renders natively.

```mermaid
graph TD
    A["Input stream (JSON/YAML)"] --> B["pipefog CLI"]
    B --> C["Mode"]
    C -->|default| D1["Parse tokens"]
    D1 --> H0["sha256 hash"]
    D1 --> D2{String type?}
    H0 --> D2
    D2 -->|alpha_word| H1["hash→syllables"]
    D2 -->|uppercase_word| H2["hash→syllables→upper"]
    D2 -->|capitalized_word| H3["hash→syllables→capitalized"]
    D2 -->|snake_case_word| H4["hash→snake_case"]
    D2 -->|datetime| H5["obfuscate_datetime"]
    D2 -->|base32_lowercase| H6["hash→base32_lower"]
    D2 -->|base32_uppercase| H7["hash→base32_upper"]
    D2 -->|no match| H8["hex encode hash"]
    H1 --> E["Output stream"]
    H2 --> E
    H3 --> E
    H4 --> E
    H5 --> E
    H6 --> E
    H7 --> E
    H8 --> E
    C -->|humanise| F["Convert bytes to syllables"]
    C -->|syllable-frequency| G["Report syllable stats"]
```

Planned features:

- ✅ Streaming-safe – Process large files through stdin/stdout with minimal memory usage.
