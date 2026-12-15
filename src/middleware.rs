//! Server-side pageviews (the PHP twin's `TrackPageview`) and the visitor that
//! [`Trackable`](crate::Trackable) models capture as.

use laravel::http::{Next, Request, Response, middleware};

use crate::config::PlausibleConfig;
use crate::data::{CaptureEventRequest, Visitor};
use crate::{php, plausible};

tokio::task_local! {
    static VISITOR: Visitor;
}

/// Captures a pageview of each successful HTML `GET` response, once the response is ready, in
/// a background task (or queued with `PLAUSIBLE_TRACKING_QUEUE`, the default). Skips `XHR`/JSON
/// requests, statuses of `300` and up, non-HTML responses, and everything when no site is
/// configured. Safe to apply globally: `.middleware(track_pageview)`.
#[middleware]
pub async fn track_pageview(request: Request, next: Next) -> Response {
    track(request, next, None).await
}

/// [`track_pageview`] for another site: `.middleware(track_pageview_for("docs.example.com".into()))`.
#[middleware]
pub async fn track_pageview_for(request: Request, next: Next, site: String) -> Response {
    track(request, next, Some(site)).await
}

/// Remembers the request's visitor (user agent and IP address) for the rest of the request, so
/// a [`Trackable`](crate::Trackable) model saved while handling it is captured as that
/// visitor, as the PHP twin reads the current request. Without it (and on queue workers and
/// in commands) models capture as `PLAUSIBLE_TRACKING_USER_AGENT` / `PLAUSIBLE_TRACKING_IP`.
#[middleware]
pub async fn remember_visitor(request: Request, next: Next) -> Response {
    let visitor = Visitor::from_request(&request);
    VISITOR.scope(visitor, next.run(request)).await
}

/// The visitor [`remember_visitor`] remembered for the current request.
pub(crate) fn current_visitor() -> Option<Visitor> {
    VISITOR.try_with(Clone::clone).ok()
}

async fn track(request: Request, next: Next, site: Option<String>) -> Response {
    let method_is_get = request.method() == http::Method::GET;
    let skips = request.ajax() || request.wants_json();
    let visitor = Visitor::from_request(&request);
    let url = php::full_url(&request.origin(), request.path(), request.uri().query());
    let referrer = request.header(http::header::REFERER).map(str::to_owned);
    let response = next.run(request).await;
    let content_type = response
        .headers()
        .get(http::header::CONTENT_TYPE)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
    if !should_track(
        method_is_get,
        skips,
        response.status().as_u16(),
        content_type.as_deref(),
    ) {
        return response;
    }
    let config = PlausibleConfig::current();
    let Some(site) = site
        .filter(|site| !site.is_empty())
        .or_else(|| config.site().map(str::to_owned))
    else {
        return response;
    };
    let mut capture = CaptureEventRequest::new(site, url);
    capture.referrer = referrer;
    let queue = config.tracking_queue();
    let started = laravel::task::background(async move {
        let api = plausible().await?;
        if queue {
            api.capture_queued(Some(&visitor), capture).await?;
        } else {
            api.capture(Some(&visitor), &capture).await?;
        }
        Ok(())
    });
    if let Err(error) = started {
        laravel::report(error);
    }
    response
}

/// The PHP twin's `shouldTrack()`: a `GET`, not `XHR` or JSON, a status below `300`, and a
/// `Content-Type` containing `text/html` (as written: the check is case-sensitive).
fn should_track(method_is_get: bool, ajax_or_json: bool, status: u16, content_type: Option<&str>) -> bool {
    method_is_get && !ajax_or_json && status < 300 && content_type.is_some_and(|value| value.contains("text/html"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_match_the_php_golden() {
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../tests/goldens/contract/tracking.json")).unwrap();
        let rules = golden["rules"].as_array().unwrap();
        assert!(rules.len() >= 10);
        for rule in rules {
            let headers = rule["headers"].as_object().unwrap();
            let ajax = headers.get("X-Requested-With").and_then(|v| v.as_str()) == Some("XMLHttpRequest");
            let json = headers.get("Accept").and_then(|v| v.as_str()).is_some_and(wants_json);
            let tracked = should_track(
                rule["method"] == "GET",
                ajax || json,
                u16::try_from(rule["status"].as_u64().unwrap()).unwrap(),
                rule["content_type"].as_str(),
            );
            assert_eq!(tracked, rule["track"].as_bool().unwrap(), "{rule}");
        }
    }

    // The golden's Accept headers are single types; Laravel Rust's `wants_json` is exercised
    // end to end in tests/middleware.rs.
    fn wants_json(accept: &str) -> bool {
        let first = accept.split(',').next().unwrap_or_default().to_ascii_lowercase();
        first.contains("/json") || first.contains("+json")
    }

    #[test]
    fn full_urls_match_the_php_golden() {
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../tests/goldens/contract/tracking.json")).unwrap();
        for case in golden["full_urls"].as_array().unwrap() {
            let uri: http::Uri = case["uri"].as_str().unwrap().parse().unwrap();
            let origin = format!("{}://{}", uri.scheme_str().unwrap(), uri.authority().unwrap());
            let path = if uri.path().is_empty() { "/" } else { uri.path() };
            assert_eq!(php::full_url(&origin, path, uri.query()), case["full_url"], "{case}");
        }
    }
}
