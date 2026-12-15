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

laravel::db::migrations!(fn queue_migrations = "tests/queue_migrations");

// The batch tables, so the sync queue runs the batch for real.
fn create_with_database() -> Application {
    common::configure()
        .with_envs([("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite::memory:")])
        .with_migrations(queue_migrations())
        .refresh_database()
        .create()
}

// #2: the fake's batch stays offline even when the queue runs its jobs.
#[laravel::test(app = create_with_database)]
async fn f2_the_fakes_batch_sends_nothing_on_a_running_queue(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(PlausibleFake::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn PlausibleApi>);
    let http = client::fake().with("*", json!({}));
    let api = plausible().await?;
    api.events()
        .set_visitor("Agent", "1.2.3.4")
        .capture_many_queued([
            CaptureEventRequest::new("a.test", "https://a.test/1"),
            CaptureEventRequest::new("a.test", "https://a.test/2"),
        ])
        .await?;
    fake.assert_event_captured_count(2);
    http.assert_nothing_sent();
    Ok(())
}

// #3: a request PHP refuses in its constructor never reaches the fake's record.
#[laravel::test(app = common::create)]
async fn f3_the_fake_records_no_query_it_refuses(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(PlausibleFake::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn PlausibleApi>);
    let api = plausible().await?;
    assert!(matches!(
        api.stats().for_site("a.test").all_time().aggregate().await,
        Err(PlausibleError::AllTimeOnV1)
    ));
    assert!(matches!(
        api.stats()
            .timeseries(&TimeseriesRequest::new("a.test").interval(Interval::Hour))
            .await,
        Err(PlausibleError::TimeseriesInterval { .. })
    ));
    assert!(fake.queries().is_empty(), "{:?}", fake.queries());
    fake.assert_nothing_queried();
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
