//! The transport: retries, the timeout over the whole body, the body cap, the rate limits and
//! the API key kept out of every message.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use laravel::http::client;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::retry_after::RetryAfter;
use plausible_for_rust_laravel::data::AggregateRequest;
use plausible_for_rust_laravel::{
    MAX_BODY_BYTES, PlausibleApi, PlausibleConfig, PlausibleError, PlausibleManager, PlausibleServiceProvider,
    plausible,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn retrying() -> Application {
    common::configure()
        .with_envs([("PLAUSIBLE_RETRY_TIMES", "2"), ("PLAUSIBLE_RETRY_SLEEP", "0")])
        .create()
}

fn http_status(error: PlausibleError) -> http::StatusCode {
    laravel::Error::from(error).status()
}

fn aggregate() -> AggregateRequest {
    AggregateRequest::new("a.test")
}

#[laravel::test(app = retrying)]
async fn server_errors_are_retried_and_client_errors_are_not(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = plausible().await?;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(client::response().status(500))
            .push(client::response().status(503))
            .push(json!({"results": {"visitors": {"value": 1}}})),
    );
    assert_eq!(api.stats().aggregate(&aggregate()).await?.status(), 200);
    http.assert_sent_count(3);

    let http = client::fake().with("*", client::response().status(502).body("down"));
    let error = api.stats().aggregate(&aggregate()).await.unwrap_err();
    assert!(
        matches!(error, PlausibleError::RequestFailed { status: 502, .. }),
        "{error}"
    );
    assert_eq!(error.status(), Some(502));
    assert_eq!(http_status(error), http::StatusCode::BAD_GATEWAY);
    http.assert_sent_count(3);

    let http = client::fake().with("*", client::response().status(422).body("{}"));
    let error = api.stats().aggregate(&aggregate()).await.unwrap_err();
    assert!(
        matches!(error, PlausibleError::RequestFailed { status: 422, .. }),
        "{error}"
    );
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_oversized_body_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with("*", client::response().body("x".repeat(MAX_BODY_BYTES + 1)));
    let error = plausible().await?.stats().aggregate(&aggregate()).await.unwrap_err();
    assert!(matches!(error, PlausibleError::ResponseTooLarge { max_bytes } if max_bytes == MAX_BODY_BYTES));
    Ok(())
}

/// A server that answers every connection with `head` and then stalls, counting connections.
async fn stalling(head: &'static [u8]) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let accepted = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&accepted);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            counter.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buffer = [0_u8; 4096];
                let _ = socket.read(&mut buffer).await;
                let _ = socket.write_all(head).await;
                tokio::time::sleep(Duration::from_secs(30)).await;
            });
        }
    });
    (url, accepted)
}

fn against(url: &str) -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, PlausibleServiceProvider)
        .with_envs([
            ("PLAUSIBLE_URL", url),
            ("PLAUSIBLE_API_KEY", "test-api-key"),
            ("PLAUSIBLE_TIMEOUT", "1"),
            ("PLAUSIBLE_RETRY_TIMES", "1"),
            ("PLAUSIBLE_RETRY_SLEEP", "0"),
            ("PLAUSIBLE_STATS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_SITES_RATELIMIT_ENABLED", "false"),
        ])
        .create()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_timeout_covers_the_body_and_a_timed_out_event_is_never_resent() {
    let (url, accepted) = stalling(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{\"results\"").await;
    let app = against(&url);
    let (stats, event) = app
        .scope(async || {
            let api = plausible().await.unwrap();
            let stats = api.stats().aggregate(&aggregate()).await;
            let event = api
                .events()
                .set_visitor("A", "1.1.1.1")
                .pageview("https://a.test/", Some("a.test"))
                .await;
            (stats, event)
        })
        .await;
    assert!(
        matches!(stats, Err(PlausibleError::TimedOut { seconds: 1 })),
        "{stats:?}"
    );
    assert!(
        matches!(event, Err(PlausibleError::TimedOut { seconds: 1 })),
        "{event:?}"
    );
    // Stats: the attempt and its retry; the event: one attempt (it may have been recorded).
    assert_eq!(accepted.load(Ordering::SeqCst), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_connection_is_retried_and_names_no_secret() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let app = against(&url);
    let error = app
        .scope(async || plausible().await.unwrap().stats().realtime("a.test").await)
        .await
        .unwrap_err();
    assert!(matches!(error, PlausibleError::Http(_)), "{error}");
    assert!(!format!("{error} {error:?}").contains("test-api-key"));
    assert_eq!(http_status(error), http::StatusCode::BAD_GATEWAY);
}

#[laravel::test(app = common::create)]
async fn the_api_key_never_shows(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let config = PlausibleConfig::current();
    assert_eq!(config.key(), Some("test-api-key"));
    assert!(!format!("{config:?}").contains("test-api-key"));
    let http = client::fake().with("*", client::response().status(401).body(r#"{"error":"bad key"}"#));
    let error = plausible().await?.stats().realtime("a.test").await.unwrap_err();
    assert!(!format!("{error} {error:?}").contains("test-api-key"));
    http.assert_sent(|request| request.header("Authorization") == Some("Bearer test-api-key"));
    // The Events API never sends the key.
    let http = client::fake().with("*", client::response().status(202));
    plausible()
        .await?
        .events()
        .set_visitor("A", "1.1.1.1")
        .pageview("https://a.test/", Some("a.test"))
        .await?;
    http.assert_sent(|request| request.header("Authorization").is_none());
    Ok(())
}

#[tokio::test]
async fn outside_an_application_nothing_panics() {
    let manager = PlausibleManager;
    assert!(matches!(
        manager.realtime("a.test").await,
        Err(PlausibleError::Framework(_))
    ));
    assert_eq!(manager.script(Some("a.test")).unwrap(), "");
    assert!(!manager.health(None).await.ok());
    assert!(plausible().await.is_err());
    assert!(PlausibleConfig::current().url().is_none());
}

fn limited() -> Application {
    Application::configure()
        .for_testing(common::DIR)
        .with_providers(|providers| {
            providers.add(HttpClientRateLimitsServiceProvider);
            providers.add(PlausibleServiceProvider);
        })
        .with_envs([
            ("PLAUSIBLE_URL", "https://plausible.test"),
            ("PLAUSIBLE_API_KEY", "test-api-key"),
            ("PLAUSIBLE_RETRY_TIMES", "0"),
            ("PLAUSIBLE_STATS_RATELIMIT", "1"),
            ("PLAUSIBLE_STATS_RATELIMIT_PER", "minute"),
            ("PLAUSIBLE_STATS_RATELIMIT_MAX_WAIT", "0"),
            ("PLAUSIBLE_STATS_RATELIMIT_JITTER", "0"),
            ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
        ])
        .create()
}

#[laravel::test(app = limited)]
async fn a_spent_budget_fails_fast_with_a_retry_hint(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("*", client::response().body("3"));
    let api = plausible().await?;
    assert_eq!(api.stats().realtime("a.test").await?, 3);
    let error = api.stats().realtime("b.test").await.unwrap_err();
    let PlausibleError::RateLimitExceeded {
        key,
        retry_after_seconds,
    } = &error
    else {
        panic!("{error}");
    };
    assert_eq!(key, "plausible:stats:app:plausible.test");
    assert!((1..=60).contains(retry_after_seconds), "{error}");
    assert_eq!(error.retry_after_seconds(), Some(*retry_after_seconds));
    assert_eq!(http_status(error), http::StatusCode::TOO_MANY_REQUESTS);
    http.assert_sent_count(1);
    // The health probe is never rate limited.
    assert!(api.health(Some("a.test")).await.reachable);
    // A missing visitor fails before it takes a slot of another surface.
    assert!(matches!(
        api.events().pageview("https://a.test/", Some("a.test")).await,
        Err(PlausibleError::VisitorRequired)
    ));
    Ok(())
}

#[laravel::test]
async fn rate_limits_without_their_provider_stop_the_boot() {
    let app = testing_for_rust_laravel::app::configure(common::DIR, PlausibleServiceProvider).create();
    let error = app.boot().await.unwrap_err();
    assert!(
        error.to_string().contains("HttpClientRateLimitsServiceProvider"),
        "{error}"
    );
    assert!(error.to_string().contains("stats, events, sites"), "{error}");
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
    limited().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn errors_carry_their_statuses() {
    use http::StatusCode;
    let cases = [
        (PlausibleError::MissingUrl, StatusCode::INTERNAL_SERVER_ERROR),
        (PlausibleError::VisitorRequired, StatusCode::INTERNAL_SERVER_ERROR),
        (PlausibleError::AllTimeOnV1, StatusCode::UNPROCESSABLE_ENTITY),
        (PlausibleError::EmptySiteUpdate, StatusCode::UNPROCESSABLE_ENTITY),
        (PlausibleError::TimedOut { seconds: 1 }, StatusCode::GATEWAY_TIMEOUT),
        (
            PlausibleError::ResponseTooLarge { max_bytes: 1 },
            StatusCode::BAD_GATEWAY,
        ),
        (
            PlausibleError::InvalidResponse { reason: "x".into() },
            StatusCode::BAD_GATEWAY,
        ),
        (
            PlausibleError::DotSegment { id: "..".into() },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (error, status) in cases {
        assert_eq!(error.retry_after_seconds(), None);
        assert_eq!(http_status(error), status);
    }
}
