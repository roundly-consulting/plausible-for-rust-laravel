//! The README's usage example, run as written.

mod common;

use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use laravel::http::client;
use laravel::testing::prelude::*;
use plausible_for_rust_laravel::data::MetricValue;
use plausible_for_rust_laravel::enums::{Metric, Property};
use plausible_for_rust_laravel::{PlausibleServiceProvider, plausible};
use serde_json::json;

/// The README's setup: both providers, the rate limits on (their default).
fn create() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, PlausibleServiceProvider)
        .with_providers(|providers| {
            providers.add(HttpClientRateLimitsServiceProvider); // the API rate limits run on it
        })
        .with_envs([
            ("PLAUSIBLE_URL", "https://plausible.test"),
            ("PLAUSIBLE_API_KEY", "test-api-key"),
            ("PLAUSIBLE_SITE", "example.com"),
            ("PLAUSIBLE_TRACKING_QUEUE", "false"),
        ])
        .create()
}

#[laravel::test(app = create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake()
        .with(
            "*/api/v1/stats/aggregate*",
            json!({"results": {"visitors": {"value": 42}, "pageviews": {"value": 99}}}),
        )
        .with(
            "*/api/v1/stats/breakdown*",
            json!({"results": [{"source": "Google", "visitors": 30}]}),
        )
        .with("*/api/event", client::response().status(202).body("ok"));
    let (user_agent, ip_address) = ("Mozilla/5.0", "203.0.113.7");

    let plausible = plausible().await?;

    // Visitors and pageviews of the last 7 days.
    let week = plausible
        .stats()
        .query()
        .metrics([Metric::Visitors, Metric::Pageviews])
        .last_7_days()
        .aggregate()
        .await?;
    let visitors = week.metric(Metric::Visitors);

    // The top traffic sources, one page of a breakdown.
    let sources = plausible
        .stats()
        .query()
        .property(Property::VisitSource)
        .breakdown()
        .await?;

    // A server-side goal event, as the visitor who triggered it.
    plausible
        .events()
        .set_visitor(user_agent, ip_address)
        .event("Signup", "https://example.com/register")
        .prop("plan", "pro")
        .send()
        .await?;

    assert_eq!(visitors, MetricValue::Int(42));
    assert_eq!(sources.rows()[0].get("source"), Some(&json!("Google")));
    http.assert_sent(|request| {
        request.url() == "https://plausible.test/api/event"
            && request.header("X-Forwarded-For") == Some("203.0.113.7")
            && request.header("Authorization").is_none()
    });
    Ok(())
}
