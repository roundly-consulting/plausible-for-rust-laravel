//! The test application and the PHP goldens.

#![allow(dead_code)]

use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use plausible_for_rust_laravel::PlausibleServiceProvider;
use plausible_for_rust_laravel::data::MetricValue;
use serde_json::{Value, json};

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// The PHP contract test's configuration: a URL and key, no default site, no rate limits.
pub const ENVS: [(&str, &str); 5] = [
    ("PLAUSIBLE_URL", "https://plausible.test"),
    ("PLAUSIBLE_API_KEY", "test-api-key"),
    ("PLAUSIBLE_STATS_RATELIMIT_ENABLED", "false"),
    ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
    ("PLAUSIBLE_SITES_RATELIMIT_ENABLED", "false"),
];

pub fn configure() -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, PlausibleServiceProvider).with_envs(ENVS)
}

pub fn create() -> Application {
    configure().create()
}

/// With `PLAUSIBLE_SITE=default.test`.
pub fn create_with_site() -> Application {
    configure().with_envs([("PLAUSIBLE_SITE", "default.test")]).create()
}

/// With no API key.
pub fn create_without_key() -> Application {
    testing_for_rust_laravel::app::configure(DIR, PlausibleServiceProvider)
        .with_envs([
            ("PLAUSIBLE_URL", "https://plausible.test"),
            ("PLAUSIBLE_STATS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_SITES_RATELIMIT_ENABLED", "false"),
        ])
        .create()
}

/// With a blank URL and no key.
pub fn create_unconfigured() -> Application {
    testing_for_rust_laravel::app::configure(DIR, PlausibleServiceProvider)
        .with_envs([
            ("PLAUSIBLE_URL", "  "),
            ("PLAUSIBLE_STATS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_SITES_RATELIMIT_ENABLED", "false"),
        ])
        .create()
}

/// The PHP contract test's frozen time.
pub fn contract_now() -> Timestamp {
    "2026-03-15T10:00:00Z".parse().unwrap_or_else(|error| panic!("{error}"))
}

/// A golden fixture, parsed.
pub fn golden(name: &str) -> Value {
    let path = format!("{DIR}/tests/goldens/contract/{name}");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// A metric value as the goldens write it: `{value, type}`, a whole float without its `.0` (PHP's
/// `json_encode`).
pub fn number(value: MetricValue) -> Value {
    match value {
        MetricValue::Int(int) => json!({"value": int, "type": "int"}),
        MetricValue::Float(float) => json!({"value": php_float(float), "type": "float"}),
    }
}

/// A JSON number as PHP's `json_encode` writes it: a whole float has no fraction.
#[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
pub fn php_float(float: f64) -> Value {
    if float.fract() == 0.0 && float.abs() < 1e15 {
        json!(float as i64)
    } else {
        json!(float)
    }
}

/// A JSON value with PHP's array semantics: whole floats lose their `.0`, empty objects are `[]`.
pub fn php(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => php_float(number.as_f64().unwrap_or_default()),
        Value::Array(items) => Value::Array(items.into_iter().map(php).collect()),
        Value::Object(fields) if fields.is_empty() => Value::Array(Vec::new()),
        Value::Object(fields) => Value::Object(fields.into_iter().map(|(key, value)| (key, php(value))).collect()),
        other => other,
    }
}
