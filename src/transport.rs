//! The one way the crate talks to Plausible (the PHP twin's `Repository::request()`,
//! `client()` and `throttled()`): the instance URL and the credentials, the surface's
//! rate-limit bucket around the whole call, Laravel's retry loop (a fixed sleep; connection
//! failures and `5xx` only; a timed-out event capture never), and a timeout that covers the
//! body, which is read up to [`MAX_BODY_BYTES`].

use std::time::Duration;

use futures_util::StreamExt as _;
use http::Method;
use http_client_rate_limits_for_rust_laravel::{Limit, rate_limits};
use laravel::context::Context;
use laravel::http::client::{self, PendingRequest};
use serde_json::Value;

use crate::config::{PlausibleConfig, Surface};
use crate::data::{ApiResponse, Visitor};
use crate::{PlausibleError, php};

/// The largest response body the crate reads: 16 MiB.
pub const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

/// Who a call speaks as.
#[derive(Debug, Clone)]
pub(crate) enum Auth {
    /// The API key, as a Bearer token (Stats and Sites APIs).
    Token,
    /// A visitor, as `User-Agent` and `X-Forwarded-For` (Events API; never the key).
    Visitor(Visitor),
}

/// One call to Plausible.
#[derive(Debug, Clone)]
pub(crate) struct Call {
    pub(crate) surface: Surface,
    pub(crate) site: Option<String>,
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) body: Option<Value>,
    pub(crate) auth: Auth,
}

impl Call {
    pub(crate) fn new(surface: Surface, method: Method, path: impl Into<String>, auth: Auth) -> Self {
        Self {
            surface,
            site: None,
            method,
            path: path.into(),
            query: Vec::new(),
            body: None,
            auth,
        }
    }

    pub(crate) fn site(mut self, site: impl Into<String>) -> Self {
        self.site = Some(site.into());
        self
    }

    pub(crate) fn query(mut self, query: Vec<(String, String)>) -> Self {
        self.query = query;
        self
    }

    pub(crate) fn body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }
}

/// Sends `call` through its surface's rate limit and returns a `2xx`/`3xx` response.
///
/// # Errors
///
/// A missing setting, an exhausted budget ([`PlausibleError::RateLimitExceeded`]), a failed
/// connection or timeout (after any retries), an oversized body, and
/// [`PlausibleError::RequestFailed`] for a `4xx`/`5xx` answer.
pub(crate) async fn send(call: Call) -> Result<ApiResponse, PlausibleError> {
    let response = send_raw(&call).await?;
    if response.status() >= 400 {
        return Err(PlausibleError::RequestFailed {
            status: response.status(),
            summary: php::body_summary(response.body()),
        });
    }
    Ok(response)
}

/// [`send`], returning a `4xx`/`5xx` answer as a response.
pub(crate) async fn send_raw(call: &Call) -> Result<ApiResponse, PlausibleError> {
    if Context::current().is_none() {
        return Err(PlausibleError::Framework(
            "Plausible needs a running Laravel application (a request, a command, a job or Application::scope).".into(),
        ));
    }
    let config = PlausibleConfig::current();
    let Some(bucket) = config.bucket(call.surface, call.site.as_deref()) else {
        return exchange(&config, call).await;
    };
    let limits = rate_limits().await.map_err(PlausibleError::framework)?;
    let mut limit = limits
        .make(Limit::new(bucket.limit, bucket.per))
        .by(bucket.key)
        .adaptive(bucket.adaptive);
    if let Some(wait) = bucket.max_wait_ms {
        limit = limit.max_wait(Duration::from_millis(wait));
    }
    if let Some(jitter) = bucket.jitter_ms {
        limit = limit.jitter(Duration::from_millis(jitter));
    }
    let response = limit
        .handle(exchange(&config, call))
        .await
        .map_err(PlausibleError::from_rate_limit)??;
    // Learn Plausible's own backoff (Retry-After on a 429) before raising on the status.
    limit
        .adapt(response.headers())
        .await
        .map_err(PlausibleError::from_rate_limit)?;
    Ok(response)
}

/// Walks a cursor-paginated Sites API list (`meta.after`) and collects each page's `key` rows,
/// every page through the `sites` budget. A missing, empty or repeated cursor ends the walk.
pub(crate) async fn paginate(
    path: &str,
    key: &str,
    site: Option<&str>,
    query: Vec<(String, String)>,
) -> Result<Vec<Value>, PlausibleError> {
    let mut rows = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let mut params = query.clone();
        if let Some(cursor) = &after {
            params.push(("after".to_owned(), cursor.clone()));
        }
        let mut call = Call::new(Surface::Sites, Method::GET, path, Auth::Token).query(params);
        call.site = site.map(str::to_owned);
        let response = send(call).await?;
        let body = response.json();
        if let Some(page) = body.get(key) {
            let items: Vec<&Value> = match page {
                Value::Array(items) => items.iter().collect(),
                Value::Object(fields) => fields.values().collect(),
                _ => Vec::new(),
            };
            rows.extend(
                items
                    .into_iter()
                    .filter(|row| row.is_array() || row.is_object())
                    .cloned(),
            );
        }
        if let Some(cursor) = after.take() {
            seen.push(cursor);
        }
        match body.pointer("/meta/after") {
            Some(Value::String(next)) if !next.is_empty() && !seen.contains(next) => after = Some(next.clone()),
            _ => return Ok(rows),
        }
    }
}

/// The health probe: one authenticated `GET`, never rate limited, retried or raised on its
/// status. `Err` carries the connection failure's message.
pub(crate) async fn probe(config: &PlausibleConfig, path: &str, query: &[(String, String)]) -> Result<u16, String> {
    let (Some(base), Some(key)) = (config.url(), config.key()) else {
        return Err(PlausibleError::MissingUrl.to_string());
    };
    let url = url(base, path, query).map_err(|error| error.to_string())?;
    let seconds = config.timeout_seconds();
    let timeout = Duration::from_secs(u64::from(seconds));
    let call = Call::new(Surface::Stats, Method::GET, path, Auth::Token);
    match attempt_once(build(&call, &url, Some(key), timeout), timeout, seconds).await {
        Ok(response) => Ok(response.status()),
        Err(Failure::Retryable(error, _) | Failure::Final(error)) => Err(error.to_string()),
    }
}

enum Failure {
    Retryable(PlausibleError, bool),
    Final(PlausibleError),
}

async fn exchange(config: &PlausibleConfig, call: &Call) -> Result<ApiResponse, PlausibleError> {
    let base = config.url().ok_or(PlausibleError::MissingUrl)?;
    let key = match &call.auth {
        Auth::Token => Some(config.key().ok_or(PlausibleError::MissingKey)?),
        Auth::Visitor(_) => None,
    };
    let url = url(base, &call.path, &call.query)?;
    let seconds = config.timeout_seconds();
    let timeout = Duration::from_secs(u64::from(seconds));
    let tries = config.retry_times().saturating_add(1);
    let sleep = Duration::from_millis(config.retry_sleep_ms());
    let events = call.surface == Surface::Events;

    let mut attempt = 1;
    loop {
        let request = build(call, &url, key, timeout);
        let last = attempt >= tries;
        match attempt_once(request, timeout, seconds).await {
            Ok(response) if response.status() >= 500 && !last => {}
            Ok(response) => return Ok(response),
            Err(Failure::Retryable(error, timed_out)) if !last && (!events || !timed_out) => {
                drop(error);
            }
            Err(Failure::Retryable(error, _) | Failure::Final(error)) => return Err(error),
        }
        tokio::time::sleep(sleep).await;
        attempt += 1;
    }
}

fn url(base: &str, path: &str, query: &[(String, String)]) -> Result<String, PlausibleError> {
    // Laravel Rust's client parses URLs per WHATWG, which resolves %2E segments; refuse them
    // rather than call another endpoint.
    if let Some(segment) = path
        .split('/')
        .find(|segment| segment.eq_ignore_ascii_case("%2E") || segment.eq_ignore_ascii_case("%2E%2E"))
    {
        return Err(PlausibleError::DotSegment {
            id: segment.replace("%2E", "."),
        });
    }
    let mut url = format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'));
    if !query.is_empty() {
        url.push('?');
        url.push_str(&php::query_string(query));
    }
    Ok(url)
}

fn build(call: &Call, url: &str, key: Option<&str>, timeout: Duration) -> PendingRequest {
    let mut request = client::request(call.method.clone(), url).timeout(timeout);
    match (&call.auth, key) {
        (Auth::Token, Some(key)) => request = request.token(key),
        (Auth::Visitor(visitor), _) => {
            request = request
                .header("User-Agent", &visitor.user_agent)
                .header("X-Forwarded-For", &visitor.ip_address);
        }
        (Auth::Token, None) => {}
    }
    if let Some(body) = &call.body {
        request = request.json(body);
    }
    request
}

async fn attempt_once(request: PendingRequest, timeout: Duration, seconds: u32) -> Result<ApiResponse, Failure> {
    let read = async {
        let streamed = request.stream().await.map_err(|error| match error {
            client::Error::Connection(_) => connection_failure(error, seconds),
            other => Failure::Final(PlausibleError::Http(other)),
        })?;
        let status = streamed.status().as_u16();
        let headers = streamed.headers().clone();
        let mut chunks = streamed.chunks();
        let mut body = Vec::new();
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(|error| connection_failure(error, seconds))?;
            if body.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
                return Err(Failure::Final(PlausibleError::ResponseTooLarge {
                    max_bytes: MAX_BODY_BYTES,
                }));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(ApiResponse::new(status, headers, body))
    };
    match tokio::time::timeout(timeout, read).await {
        Ok(outcome) => outcome,
        Err(_) => Err(Failure::Retryable(PlausibleError::TimedOut { seconds }, true)),
    }
}

// The client's own timeout and ours read as one error: the budget covers the whole exchange.
fn connection_failure(error: client::Error, seconds: u32) -> Failure {
    if error.is_timeout() {
        Failure::Retryable(PlausibleError::TimedOut { seconds }, true)
    } else {
        Failure::Retryable(PlausibleError::Http(error), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_join_like_laravels_base_url() {
        let query = vec![("a b".to_owned(), "x/y".to_owned())];
        assert_eq!(
            url("https://p.test/base/", "/api/event", &query).ok().as_deref(),
            Some("https://p.test/base/api/event?a%20b=x%2Fy")
        );
        assert!(matches!(
            url("https://p.test", "/api/v1/sites/%2E%2E", &[]),
            Err(PlausibleError::DotSegment { id }) if id == ".."
        ));
    }
}
