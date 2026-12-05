//! The PHP behaviours the wire formats depend on, reproduced byte for byte: Guzzle's RFC 3986
//! query strings, `rawurlencode`, the `(int)` cast of a response body, `json_encode` with its
//! default flags, Guzzle's body summary, `parse_url`'s host and Laravel's `fullUrl()`. The
//! `requests.json`, `results.json`, `errors.json`, `stats-cache.json`, `rate-limits.json` and
//! `tracking.json` goldens pin each one against the PHP twin.

use std::cmp::Ordering;
use std::fmt::Write as _;

use serde_json::Value;

/// `rawurlencode`: every byte but `A-Z a-z 0-9 - _ . ~` as `%XX` (upper-case hex).
pub(crate) fn rawurlencode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// `http_build_query($pairs, '', '&', PHP_QUERY_RFC3986)` for flat string pairs, as Guzzle sends
/// a request's `query` option.
pub(crate) fn query_string(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", rawurlencode(key), rawurlencode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// One URL path segment (`Repository::segment()`): `rawurlencode`, with `.` and `..` spelled
/// `%2E` so they can't climb out of the path.
pub(crate) fn segment(value: &str) -> String {
    let encoded = rawurlencode(value);
    if encoded == "." || encoded == ".." {
        encoded.replace('.', "%2E")
    } else {
        encoded
    }
}

/// PHP's `(int) $string`: leading whitespace, then the longest numeric prefix (an integer, a
/// decimal or an exponent form); `0` when there is none. A float result is truncated toward
/// zero and saturates at the `i64` bounds, as `zend_dval_to_lval_cap` does.
pub(crate) fn int_cast(value: &str) -> i64 {
    let bytes = value
        .trim_start_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}'])
        .as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let integer_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut integer_digits = end - integer_start;
    let mut is_float = false;
    if bytes.get(end) == Some(&b'.') {
        let fraction_start = end + 1;
        let mut fraction_end = fraction_start;
        while bytes.get(fraction_end).is_some_and(u8::is_ascii_digit) {
            fraction_end += 1;
        }
        if integer_digits > 0 || fraction_end > fraction_start {
            is_float = true;
            integer_digits += fraction_end - fraction_start;
            end = fraction_end;
        }
    }
    if integer_digits == 0 {
        return 0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let digits_start = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        if exponent_end > digits_start {
            is_float = true;
            end = exponent_end;
        }
    }
    let number = String::from_utf8_lossy(&bytes[..end]);
    if !is_float && let Ok(integer) = number.parse::<i64>() {
        return integer;
    }
    number.parse::<f64>().map_or(0, cap)
}

// PHP's zend_dval_to_lval_cap: truncate, saturating at the bounds; NaN reads 0.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn cap(value: f64) -> i64 {
    if value.is_nan() {
        0
    } else if value >= i64::MAX as f64 {
        i64::MAX
    } else if value <= i64::MIN as f64 {
        i64::MIN
    } else {
        value.trunc() as i64
    }
}

/// `json_encode($value)` with PHP's default flags: compact, `/` escaped as `\/`, every non-ASCII
/// character as a `\uXXXX` escape (lower-case hex, UTF-16 surrogate pairs).
pub(crate) fn json_encode(value: &Value) -> String {
    let mut out = String::new();
    encode_into(value, &mut out);
    out
}

fn encode_into(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(text) => encode_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_into(item, out);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            out.push('{');
            for (index, (key, item)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_string(key, out);
                out.push(':');
                encode_into(item, out);
            }
            out.push('}');
        }
    }
}

fn encode_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => out.push(character),
            other => {
                let mut units = [0_u16; 2];
                for unit in other.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
}

/// The `md5` hex digest PHP's `md5()` returns.
pub(crate) fn md5(value: &str) -> String {
    use md5::{Digest, Md5};
    hex::encode(Md5::digest(value.as_bytes()))
}

/// Guzzle's `Message::bodySummary($response, 120)`: the first 120 bytes, `' (truncated...)'` when
/// there is more, and `None` for an empty body or one that isn't printable UTF-8 text.
pub(crate) fn body_summary(body: &[u8]) -> Option<String> {
    const TRUNCATE_AT: usize = 120;
    if body.is_empty() {
        return None;
    }
    let head = body.get(..TRUNCATE_AT).unwrap_or(body);
    let mut summary = std::str::from_utf8(head).ok()?.to_owned();
    if body.len() > TRUNCATE_AT {
        summary.push_str(" (truncated...)");
    }
    summary.chars().all(printable).then_some(summary)
}

// The /[^\pL\pM\pN\pP\pS\pZ\n\r\t]/u class: no control (Cc), format (Cf) or private-use (Co)
// character other than the three whitespace controls.
fn printable(character: char) -> bool {
    if matches!(character, '\n' | '\r' | '\t') {
        return true;
    }
    if character.is_control() {
        return false;
    }
    let code = u32::from(character);
    let format = matches!(
        code,
        0xAD | 0x600..=0x605
            | 0x61C
            | 0x6DD
            | 0x70F
            | 0x890..=0x891
            | 0x8E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    );
    let private_use = matches!(code, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x10_0000..=0x10_FFFD);
    !format && !private_use
}

/// `parse_url($url, PHP_URL_HOST)`: the host of an absolute (`scheme://`) or protocol-relative
/// (`//`) URL, without user info or port; `None` for anything else.
pub(crate) fn url_host(url: &str) -> Option<String> {
    let rest = if let Some(rest) = url.strip_prefix("//") {
        rest
    } else {
        let (scheme, rest) = url.split_once("://")?;
        let mut characters = scheme.chars();
        let valid = characters.next().is_some_and(|first| first.is_ascii_alphabetic())
            && characters.all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.'));
        if !valid {
            return None;
        }
        rest
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_and_port = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if host_and_port.starts_with('[') {
        host_and_port.find(']').map_or(host_and_port, |close| {
            host_and_port.get(..=close).unwrap_or(host_and_port)
        })
    } else {
        host_and_port.split(':').next().unwrap_or_default()
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// Laravel's `Request::fullUrl()`: the URL without trailing slashes, then Symfony's normalized
/// query string (parsed as `parse_str` does, keys sorted, re-encoded RFC 3986).
pub(crate) fn full_url(origin: &str, path: &str, query: Option<&str>) -> String {
    let url = format!("{origin}{path}").trim_end_matches('/').to_owned();
    let query = normalize_query(query.unwrap_or_default());
    if query.is_empty() {
        return url;
    }
    let question = if path.is_empty() || path == "/" { "/?" } else { "?" };
    format!("{url}{question}{query}")
}

#[derive(Debug, Clone)]
enum Node {
    Leaf(String),
    Tree(Vec<(Key, Node)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Int(i64),
    Text(String),
}

impl Key {
    fn of(name: &str) -> Self {
        // PHP turns a canonical decimal integer key into an int key.
        let canonical = name == "0" || !(name.starts_with('0') || name.starts_with("-0") || name.starts_with('+'));
        match name.parse::<i64>() {
            Ok(number) if canonical => Self::Int(number),
            _ => Self::Text(name.to_owned()),
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Int(number) => number.to_string(),
            Self::Text(text) => text.clone(),
        }
    }

    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Int(left), Self::Int(right)) => left.cmp(right),
            _ => self.text().cmp(&other.text()),
        }
    }
}

fn urldecode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        match byte {
            b'+' => decoded.push(b' '),
            b'%' => {
                let hex = bytes.get(index + 1..index + 3).and_then(|pair| {
                    std::str::from_utf8(pair)
                        .ok()
                        .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                });
                if let Some(value) = hex {
                    decoded.push(value);
                    index += 2;
                } else {
                    decoded.push(b'%');
                }
            }
            other => decoded.push(other),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn normalize_query(query: &str) -> String {
    let mut root: Vec<(Key, Node)> = Vec::new();
    for piece in query.split('&') {
        let piece = piece.split('\0').next().unwrap_or_default();
        if piece.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = piece.split_once('=').unwrap_or((piece, ""));
        let key = urldecode(raw_key);
        let key = key.split('\0').next().unwrap_or_default().trim_start_matches(' ');
        if key.is_empty() {
            continue;
        }
        let value = urldecode(raw_value);
        let (base, path) = split_brackets(key);
        insert(&mut root, Key::Text(base), &path, value);
    }
    root.sort_by(|(left, _), (right, _)| left.compare(right));
    let mut pairs = Vec::new();
    for (key, node) in &root {
        build(&rawurlencode(&key.text()), node, &mut pairs);
    }
    pairs.join("&")
}

// `name[a][]` → (`name`, ["a", ""]); a `[` without its `]` keeps the whole name.
fn split_brackets(key: &str) -> (String, Vec<String>) {
    let Some(open) = key.find('[') else {
        return (key.to_owned(), Vec::new());
    };
    let base = key.get(..open).unwrap_or_default().to_owned();
    let mut rest = key.get(open..).unwrap_or_default();
    let mut path = Vec::new();
    while let Some(after) = rest.strip_prefix('[') {
        let Some(close) = after.find(']') else {
            break;
        };
        path.push(after.get(..close).unwrap_or_default().to_owned());
        rest = after.get(close + 1..).unwrap_or_default();
    }
    if path.is_empty() {
        return (key.to_owned(), Vec::new());
    }
    (base, path)
}

fn insert(level: &mut Vec<(Key, Node)>, key: Key, path: &[String], value: String) {
    let key = match key {
        Key::Text(text) => Key::of(&text),
        int @ Key::Int(_) => int,
    };
    let Some((next, rest)) = path.split_first() else {
        set(level, key, Node::Leaf(value));
        return;
    };
    let position = level.iter().position(|(existing, _)| *existing == key);
    let index = if let Some(index) = position {
        if !matches!(level.get(index), Some((_, Node::Tree(_))))
            && let Some(slot) = level.get_mut(index)
        {
            slot.1 = Node::Tree(Vec::new());
        }
        index
    } else {
        level.push((key, Node::Tree(Vec::new())));
        level.len() - 1
    };
    if let Some((_, Node::Tree(children))) = level.get_mut(index) {
        let child_key = if next.is_empty() {
            let max = children
                .iter()
                .filter_map(|(key, _)| match key {
                    Key::Int(number) => Some(*number),
                    Key::Text(_) => None,
                })
                .max();
            Key::Int(max.map_or(0, |max| max.saturating_add(1)))
        } else {
            Key::Text(next.clone())
        };
        insert(children, child_key, rest, value);
    }
}

fn set(level: &mut Vec<(Key, Node)>, key: Key, node: Node) {
    if let Some(slot) = level.iter_mut().find(|(existing, _)| *existing == key) {
        slot.1 = node;
    } else {
        level.push((key, node));
    }
}

fn build(prefix: &str, node: &Node, pairs: &mut Vec<String>) {
    match node {
        Node::Leaf(value) => pairs.push(format!("{prefix}={}", rawurlencode(value))),
        Node::Tree(children) => {
            for (key, child) in children {
                build(&format!("{prefix}%5B{}%5D", rawurlencode(&key.text())), child, pairs);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rawurlencode_keeps_only_the_unreserved_bytes() {
        assert_eq!(rawurlencode("a b~c*d&e=f+g/ž"), "a%20b~c%2Ad%26e%3Df%2Bg%2F%C5%BE");
        assert_eq!(segment("."), "%2E");
        assert_eq!(segment(".."), "%2E%2E");
        assert_eq!(segment("..."), "...");
    }

    #[test]
    fn json_encode_escapes_as_php() {
        let value = serde_json::json!({"a/b": "žltá \"x\"\n\u{1F600}", "n": [1, 2.5, null, true]});
        assert_eq!(
            json_encode(&value),
            r#"{"a\/b":"\u017elt\u00e1 \"x\"\n\ud83d\ude00","n":[1,2.5,null,true]}"#
        );
    }

    #[test]
    fn body_summary_rejects_controls_and_broken_utf8() {
        assert_eq!(body_summary(b""), None);
        assert_eq!(body_summary(b"a\x01b"), None);
        assert_eq!(body_summary("a\u{200B}b".as_bytes()), None);
        assert_eq!(body_summary("a\u{E000}".as_bytes()), None);
        assert_eq!(body_summary(b"ok\r\n\t"), Some("ok\r\n\t".to_owned()));
        // 120 bytes end inside a two-byte character: PHP's /u match fails, so no summary.
        let split = format!("a{}", "é".repeat(60));
        assert_eq!(body_summary(split.as_bytes()), None);
    }

    #[test]
    fn url_host_reads_like_parse_url() {
        assert_eq!(
            url_host("https://user:pw@Example.org:8443/x?y#z").as_deref(),
            Some("Example.org")
        );
        assert_eq!(url_host("//cdn.test/a").as_deref(), Some("cdn.test"));
        assert_eq!(url_host("http://[::1]:80/").as_deref(), Some("[::1]"));
        assert_eq!(url_host("not a url"), None);
        assert_eq!(url_host("1http://x"), None);
        assert_eq!(url_host("http://"), None);
    }

    #[test]
    fn nested_query_keys_follow_parse_str() {
        assert_eq!(normalize_query("a[x][]=1&a[x][]=2&a=3"), "a=3");
        assert_eq!(
            normalize_query("b[]=1&b[5]=2&b[]=3"),
            "b%5B0%5D=1&b%5B5%5D=2&b%5B6%5D=3"
        );
        assert_eq!(normalize_query("=x&&%2B5=a&k=v"), "%2B5=a&k=v");
        assert_eq!(normalize_query("10=a&9=b&x=c"), "9=b&10=a&x=c");
        assert_eq!(normalize_query("%zz=1"), "%25zz=1");
    }
}
