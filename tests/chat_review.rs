//! Regressions from the claude.ai chat review (2026-12-15).

mod common;

use std::sync::Arc;

use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use plausible_for_rust_laravel::data::{CaptureEventRequest, Filter, TimeseriesRequest};
use plausible_for_rust_laravel::enums::Interval;
use plausible_for_rust_laravel::{PlausibleApi, PlausibleError, PlausibleFake, plausible};
use serde_json::json;

fn create_in_new_york() -> Application {
    common::configure()
        .with_envs([("APP_TIMEZONE", "America/New_York")])
        .create()
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap_or_else(|error| panic!("{text}: {error}"))
}

// #1: a zone-less timeseries date is the app zone's, as Carbon::parse reads it in app.timezone.
#[laravel::test(app = create_in_new_york)]
async fn f1_timeseries_dates_without_a_zone_are_the_application_zones(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with(
        "*/timeseries*",
        json!({"results": [
            {"date": "2026-03-14", "visitors": 1},
            {"date": "2026-03-14 10:30:00", "visitors": 2},
            {"date": "2026-03-14T10:30:00+00:00", "visitors": 3},
            {"date": "2026-03", "visitors": 4},
        ]}),
    );
    let api = plausible().await?;
    let points = api
        .stats()
        .timeseries_result(&TimeseriesRequest::new("a.test"))
        .await?
        .points;
    assert_eq!(points[0].date, at("2026-03-14T00:00:00-04:00"));
    assert_eq!(points[1].date, at("2026-03-14T10:30:00-04:00"));
    assert_eq!(points[2].date, at("2026-03-14T10:30:00Z"));
    assert_eq!(points[3].date, at("2026-03-01T00:00:00-05:00"));
    Ok(())
}


// #4: a JSON list of values is the value list, as PHP's `is_array($v) ? array_values($v) : [$v]`.
#[test]
fn f4_a_json_list_filter_value_is_the_list() {
    let list = Filter::condition("is", "visit:browser", json!(["Chrome", "Firefox"]));
    assert_eq!(list.to_json(), json!(["is", "visit:browser", ["Chrome", "Firefox"]]));
    let map = Filter::condition("is", "visit:city", json!({"a": 1, "b": 2}));
    assert_eq!(map.to_json(), json!(["is", "visit:city", [1, 2]]));
    let scalar = Filter::condition("is", "visit:browser", json!("Chrome"));
    assert_eq!(scalar.to_json(), json!(["is", "visit:browser", ["Chrome"]]));
}
