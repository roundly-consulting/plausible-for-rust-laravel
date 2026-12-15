use std::fmt;

use bytes::Bytes;
use http::HeaderMap;
use laravel::time::{Timestamp, civil, tz};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::PlausibleError;
use crate::config::PlausibleConfig;

/// A Plausible response: the status, headers and (bounded) body, as the PHP twin returns the raw
/// `Response` of `aggregate()`, `timeseries()`, `breakdown()` and `capture()`.
#[derive(Clone)]
pub struct ApiResponse {
    status: u16,
    headers: HeaderMap,
    body: Bytes,
}

impl fmt::Debug for ApiResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ApiResponse")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .finish_non_exhaustive()
    }
}

impl ApiResponse {
    /// A response.
    pub fn new(status: u16, headers: HeaderMap, body: impl Into<Bytes>) -> Self {
        Self {
            status,
            headers,
            body: body.into(),
        }
    }

    /// A `200` response with a JSON body.
    pub fn json_ok(body: &Value) -> Self {
        Self::new(200, HeaderMap::new(), body.to_string())
    }

    /// The status.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Whether the status is `2xx`.
    pub fn successful(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// The body.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The body as text (invalid UTF-8 replaced).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body as JSON; `Value::Null` when it isn't JSON, as PHP's `json()` reads `null`.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// The body decoded as `T`.
    ///
    /// # Errors
    ///
    /// When the body isn't JSON of that shape.
    pub fn json_as<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }

    /// One key of the JSON body, `Value::Null` when absent.
    pub(crate) fn json_key(&self, key: &str) -> Value {
        match self.json() {
            Value::Object(mut fields) => fields.remove(key).unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }
}

/// A metric's value: an integer, or a decimal such as a bounce rate, as Plausible sent it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MetricValue {
    /// A whole number.
    Int(i64),
    /// A decimal.
    Float(f64),
}

impl MetricValue {
    /// The value of a JSON number; `None` for anything else.
    pub fn from_json(value: &Value) -> Option<Self> {
        let Value::Number(number) = value else {
            return None;
        };
        number
            .as_i64()
            .map(Self::Int)
            .or_else(|| number.as_f64().map(Self::Float))
    }

    // `?? 0` of a metric: missing, null or not a number reads 0.
    pub(crate) fn or_zero(value: Option<&Value>) -> Self {
        value.and_then(Self::from_json).unwrap_or(Self::Int(0))
    }

    /// The value as a float.
    #[allow(clippy::cast_precision_loss)]
    pub fn as_f64(self) -> f64 {
        match self {
            Self::Int(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    /// The value as an integer, when it is one.
    pub fn as_i64(self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(value),
            Self::Float(_) => None,
        }
    }
}

impl fmt::Display for MetricValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(value) => value.fmt(formatter),
            Self::Float(value) => value.fmt(formatter),
        }
    }
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

fn list(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        Value::Object(fields) => fields.into_iter().map(|(_, value)| value).collect(),
        _ => Vec::new(),
    }
}

/// The totals of `aggregate()`: `{"visitors": {"value": 3, "change": 10}, …}`.
#[derive(Debug, Clone)]
pub struct AggregateResult {
    /// The raw `results` object.
    pub results: Map<String, Value>,
    response: ApiResponse,
}

impl AggregateResult {
    /// The result of a response.
    pub fn from_response(response: ApiResponse) -> Self {
        Self {
            results: object(response.json_key("results")),
            response,
        }
    }

    /// A metric's value; `0` when Plausible didn't return it.
    pub fn metric(&self, metric: impl AsRef<str>) -> MetricValue {
        MetricValue::or_zero(self.entry(metric.as_ref()).and_then(|entry| entry.get("value")))
    }

    /// A metric's change against the previous period, when compared.
    pub fn change(&self, metric: impl AsRef<str>) -> Option<MetricValue> {
        self.entry(metric.as_ref())
            .and_then(|entry| entry.get("change"))
            .and_then(MetricValue::from_json)
    }

    /// Whether Plausible returned the metric.
    pub fn has(&self, metric: impl AsRef<str>) -> bool {
        self.results.contains_key(metric.as_ref())
    }

    /// Every metric's value, in Plausible's order.
    pub fn collect(&self) -> Vec<(String, MetricValue)> {
        self.results
            .iter()
            .map(|(name, entry)| (name.clone(), MetricValue::or_zero(entry.get("value"))))
            .collect()
    }

    /// The response.
    pub fn response(&self) -> &ApiResponse {
        &self.response
    }

    fn entry(&self, metric: &str) -> Option<&Value> {
        self.results.get(metric)
    }
}

/// One point of a timeseries.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeseriesPoint {
    /// The bucket's date (midnight in the application's time zone for a day or month).
    pub date: Timestamp,
    /// The metrics, `date` excluded.
    pub metrics: Map<String, Value>,
}

impl TimeseriesPoint {
    /// A metric's value; `0` when absent.
    pub fn metric(&self, metric: impl AsRef<str>) -> MetricValue {
        MetricValue::or_zero(self.metrics.get(metric.as_ref()))
    }
}

/// The points of `timeseries()`.
#[derive(Debug, Clone)]
pub struct TimeseriesResult {
    /// The points, in Plausible's order.
    pub points: Vec<TimeseriesPoint>,
    response: ApiResponse,
}

impl TimeseriesResult {
    /// The result of a response. A row without a `date` is dated now, as PHP's
    /// `Carbon::parse('now')` dates it. A date or date-time without an offset is read in the
    /// application's time zone (`APP_TIMEZONE`), as Carbon reads it in `app.timezone`.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::InvalidResponse`] for a `date` that isn't a date (PHP's Carbon throws).
    pub fn from_response(response: ApiResponse) -> Result<Self, PlausibleError> {
        let zone = PlausibleConfig::current().time_zone().unwrap_or(tz::TimeZone::UTC);
        let mut points = Vec::new();
        for row in list(response.json_key("results")) {
            let Value::Object(mut metrics) = row else {
                continue;
            };
            let date = match metrics.shift_remove("date") {
                Some(Value::String(date)) => parse_date(&date, &zone)?,
                _ => laravel::now().timestamp(),
            };
            points.push(TimeseriesPoint { date, metrics });
        }
        Ok(Self { points, response })
    }

    /// The points.
    pub fn points(&self) -> &[TimeseriesPoint] {
        &self.points
    }

    /// The response.
    pub fn response(&self) -> &ApiResponse {
        &self.response
    }
}

// Carbon::parse in the app's zone: a date, a date-time, or an instant with an offset.
fn parse_date(value: &str, zone: &tz::TimeZone) -> Result<Timestamp, PlausibleError> {
    let trimmed = value.trim();
    if let Ok(instant) = trimmed.parse::<Timestamp>() {
        return Ok(instant);
    }
    if let Ok(moment) = trimmed.parse::<civil::DateTime>() {
        return moment
            .to_zoned_datetime(zone.clone())
            .map(|zoned| zoned.timestamp())
            .map_err(|error| invalid_date(value, &error));
    }
    if let Ok(date) = trimmed.parse::<civil::Date>() {
        return date
            .to_zoned_datetime(zone.clone())
            .map(|zoned| zoned.timestamp())
            .map_err(|error| invalid_date(value, &error));
    }
    if let Ok(month) = civil::Date::strptime("%Y-%m-%d", format!("{trimmed}-01")) {
        return month
            .to_zoned_datetime(zone.clone())
            .map(|zoned| zoned.timestamp())
            .map_err(|error| invalid_date(value, &error));
    }
    Err(PlausibleError::InvalidResponse {
        reason: format!("[{value}] is not a date"),
    })
}

fn invalid_date(value: &str, error: &impl fmt::Display) -> PlausibleError {
    PlausibleError::InvalidResponse {
        reason: format!("[{value}] is not a date: {error}"),
    }
}

/// One row of a v1 breakdown: the property's value and the metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct BreakdownRow {
    /// The row as Plausible sent it.
    pub data: Map<String, Value>,
}

impl BreakdownRow {
    /// A field (the property's value under its short name, such as `source`).
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key).filter(|value| !value.is_null())
    }

    /// A metric's value; `0` when absent or not a number.
    pub fn metric(&self, metric: impl AsRef<str>) -> MetricValue {
        MetricValue::or_zero(self.data.get(metric.as_ref()))
    }
}

/// The rows of `breakdown()`.
#[derive(Debug, Clone)]
pub struct BreakdownResult {
    /// The rows of this page.
    pub rows: Vec<BreakdownRow>,
    response: ApiResponse,
}

impl BreakdownResult {
    /// The result of a response.
    pub fn from_response(response: ApiResponse) -> Self {
        let rows = list(response.json_key("results"))
            .into_iter()
            .filter_map(|row| match row {
                Value::Object(data) => Some(BreakdownRow { data }),
                _ => None,
            })
            .collect();
        Self { rows, response }
    }

    /// The rows.
    pub fn rows(&self) -> &[BreakdownRow] {
        &self.rows
    }

    /// The response.
    pub fn response(&self) -> &ApiResponse {
        &self.response
    }
}

/// One row of a v2 query: the metric values in the query's metric order, the dimension values
/// in its dimension order.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryRow {
    /// The metric values.
    pub metrics: Vec<Value>,
    /// The dimension values.
    pub dimensions: Vec<Value>,
}

impl QueryRow {
    /// The metric at `index`; `0` when absent.
    pub fn metric(&self, index: usize) -> MetricValue {
        MetricValue::or_zero(self.metrics.get(index))
    }

    /// The dimension at `index`, when it is text.
    pub fn dimension(&self, index: usize) -> Option<&str> {
        self.dimensions.get(index).and_then(Value::as_str)
    }
}

/// The rows of `run()`, the Stats API v2.
#[derive(Debug, Clone)]
pub struct QueryResult {
    /// The rows.
    pub rows: Vec<QueryRow>,
    /// The `meta` object (time labels, total rows, …).
    pub meta: Map<String, Value>,
    /// The `query` object: the query as Plausible ran it.
    pub query: Map<String, Value>,
    response: ApiResponse,
}

impl QueryResult {
    /// The result of a response.
    pub fn from_response(response: ApiResponse) -> Self {
        let rows = list(response.json_key("results"))
            .into_iter()
            .filter_map(|row| {
                let Value::Object(mut row) = row else {
                    return None;
                };
                Some(QueryRow {
                    metrics: list_only(row.remove("metrics")),
                    dimensions: list_only(row.remove("dimensions")),
                })
            })
            .collect();
        Self {
            rows,
            meta: object(response.json_key("meta")),
            query: object(response.json_key("query")),
            response,
        }
    }

    /// The rows.
    pub fn rows(&self) -> &[QueryRow] {
        &self.rows
    }

    /// The response.
    pub fn response(&self) -> &ApiResponse {
        &self.response
    }
}

// array_values() of an array-or-object, [] for anything else.
fn list_only(value: Option<Value>) -> Vec<Value> {
    value.map_or_else(Vec::new, list)
}

/// The raw payload of a Sites API answer: the object (or list) as sent, `[]` for anything
/// else.
fn payload(value: Value) -> Value {
    match value {
        Value::Object(_) | Value::Array(_) => value,
        _ => Value::Array(Vec::new()),
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// A site.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteResult {
    /// The domain.
    pub domain: Option<String>,
    /// The timezone.
    pub timezone: Option<String>,
    /// The payload as Plausible sent it.
    pub data: Value,
}

impl SiteResult {
    /// The site of a payload.
    pub fn from_json(data: Value) -> Self {
        let data = payload(data);
        Self {
            domain: text(&data, "domain"),
            timezone: text(&data, "timezone"),
            data,
        }
    }

    /// The site of a response.
    pub fn from_response(response: &ApiResponse) -> Self {
        Self::from_json(response.json())
    }
}

/// A goal's id: Plausible sends a number, some instances a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GoalId {
    /// A numeric id.
    Int(i64),
    /// A string id.
    String(String),
}

impl fmt::Display for GoalId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(id) => id.fmt(formatter),
            Self::String(id) => id.fmt(formatter),
        }
    }
}

impl From<i64> for GoalId {
    fn from(id: i64) -> Self {
        Self::Int(id)
    }
}

impl From<i32> for GoalId {
    fn from(id: i32) -> Self {
        Self::Int(i64::from(id))
    }
}

impl From<&str> for GoalId {
    fn from(id: &str) -> Self {
        Self::String(id.to_owned())
    }
}

impl From<String> for GoalId {
    fn from(id: String) -> Self {
        Self::String(id)
    }
}

/// A goal.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalResult {
    /// The id.
    pub id: Option<GoalId>,
    /// `event` or `page`.
    pub goal_type: Option<String>,
    /// The event name of an event goal.
    pub event_name: Option<String>,
    /// The page path of a page goal.
    pub page_path: Option<String>,
    /// The payload as Plausible sent it.
    pub data: Value,
}

impl GoalResult {
    /// The goal of a payload.
    pub fn from_json(data: Value) -> Self {
        let data = payload(data);
        let id = match data.get("id") {
            Some(Value::String(id)) => Some(GoalId::String(id.clone())),
            Some(Value::Number(id)) => id.as_i64().map(GoalId::Int),
            _ => None,
        };
        Self {
            id,
            goal_type: text(&data, "goal_type"),
            event_name: text(&data, "event_name"),
            page_path: text(&data, "page_path"),
            data,
        }
    }

    /// The goal of a response.
    pub fn from_response(response: &ApiResponse) -> Self {
        Self::from_json(response.json())
    }
}

/// A shared dashboard link.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedLinkResult {
    /// The link's name.
    pub name: Option<String>,
    /// The link.
    pub url: Option<String>,
    /// The payload as Plausible sent it.
    pub data: Value,
}

impl SharedLinkResult {
    /// The link of a payload.
    pub fn from_json(data: Value) -> Self {
        let data = payload(data);
        Self {
            name: text(&data, "name"),
            url: text(&data, "url"),
            data,
        }
    }

    /// The link of a response.
    pub fn from_response(response: &ApiResponse) -> Self {
        Self::from_json(response.json())
    }
}

/// The outcome of `health()`: whether the crate is configured, Plausible answers, and the key
/// is accepted.
// The PHP twin's four flags, field for field.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthResult {
    /// `PLAUSIBLE_URL` is set.
    pub has_url: bool,
    /// `PLAUSIBLE_API_KEY` is set.
    pub has_key: bool,
    /// Plausible answered.
    pub reachable: bool,
    /// The key was accepted.
    pub authorized: bool,
    /// The probe's HTTP status.
    pub status: Option<u16>,
    /// What to do about it.
    pub message: String,
}

impl HealthResult {
    /// Both the URL and the key are set.
    pub fn is_configured(&self) -> bool {
        self.has_url && self.has_key
    }

    /// Configured, reachable and authorized.
    pub fn ok(&self) -> bool {
        self.is_configured() && self.reachable && self.authorized
    }
}
