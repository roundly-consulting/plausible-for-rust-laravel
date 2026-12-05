//! The fluent query's walks and cache, the data types and the enums.

mod common;

use std::ops::ControlFlow;
use std::time::Duration;

use futures_util::StreamExt as _;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use plausible_for_rust_laravel::data::{
    ApiResponse, CaptureEventRequest, DateRange, Filter, MetricValue, OrderBy, QueryRequest, Revenue,
};
use plausible_for_rust_laravel::enums::{Dimension, FilterOperator, GoalType, Interval, Metric, Period, Property};
use plausible_for_rust_laravel::{PlausibleError, plausible};
use serde_json::{Value, json};

fn page(rows: &[&str]) -> Value {
    json!({"results": rows.iter().map(|source| json!({"source": source, "visitors": 1})).collect::<Vec<_>>()})
}

#[laravel::test(app = common::create)]
async fn the_cursor_walks_every_page(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(page(&["a", "b"]))
            .push(page(&["c", "d"]))
            .push(page(&["e"])),
    );
    let api = plausible().await?;
    let query = api
        .stats()
        .for_site("a.test")
        .property(Property::VisitSource)
        .per_page(2);
    let rows: Vec<String> = query
        .cursor()
        .map(|row| row.unwrap().get("source").unwrap().as_str().unwrap().to_owned())
        .collect()
        .await;
    assert_eq!(rows, ["a", "b", "c", "d", "e"]);
    http.assert_sent_count(3);
    assert!(http.sent()[2].url().contains("page=3"));

    let _http = client::fake().with("*", client::sequence().push(page(&["a", "b"])).push(page(&["c", "d"])));
    let mut seen = Vec::new();
    query
        .each(|row| {
            seen.push(row.get("source").cloned());
            if seen.len() == 3 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .await?;
    assert_eq!(seen.len(), 3);

    let unpropertied = api.stats().for_site("a.test");
    let first = std::pin::pin!(unpropertied.cursor()).next().await.unwrap();
    assert!(matches!(first, Err(PlausibleError::MissingProperty)));
    assert!(matches!(
        unpropertied.each(|_| ControlFlow::Continue(())).await,
        Err(PlausibleError::MissingProperty)
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn cached_terminals_ask_plausible_once(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake()
        .with("*/realtime/*", client::response().body("5"))
        .with(
            "*/api/v2/query",
            json!({"results": [{"metrics": [3], "dimensions": ["x"]}], "meta": {}}),
        )
        .with(
            "*/timeseries*",
            json!({"results": [{"date": "2026-01-01", "visitors": 2}]}),
        )
        .with("*", json!({"results": {"visitors": {"value": 9}}}));
    let api = plausible().await?;
    let query = api.stats().for_site("a.test").cache(Duration::from_secs(60), None);
    for _ in 0..2 {
        assert_eq!(query.aggregate().await?.metric(Metric::Visitors), MetricValue::Int(9));
        assert_eq!(query.timeseries().await?.points().len(), 1);
        assert_eq!(query.realtime().await?, 5);
        assert_eq!(query.run().await?.rows()[0].dimension(0), Some("x"));
        query.clone().property("visit:source").breakdown().await?;
    }
    http.assert_sent_count(5);

    let stored = api
        .stats()
        .for_site("b.test")
        .cache(Duration::from_secs(60), Some("memory"));
    stored.aggregate().await?;
    stored.aggregate().await?;
    http.assert_sent_count(6);

    // A failure is not cached.
    let failing = client::fake().with("*", client::response().status(500));
    let broken = api.stats().for_site("c.test").cache(Duration::from_secs(60), None);
    assert!(matches!(
        broken.aggregate().await,
        Err(PlausibleError::RequestFailed { status: 500, .. })
    ));
    assert!(broken.realtime().await.is_err());
    assert!(broken.run().await.is_err());
    failing.assert_sent_count(3);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn typed_answers_from_the_handles(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake()
        .with(
            "*/aggregate*",
            json!({"results": {"visitors": {"value": 4, "change": 1.5}}}),
        )
        .with(
            "*/timeseries*",
            json!({"results": [{"date": "2026-01-01", "visitors": 2}]}),
        )
        .with("*/breakdown*", page(&["x"]));
    let api = plausible().await?;
    let stats = api.stats();
    let aggregate = stats
        .aggregate_result(&plausible_for_rust_laravel::data::AggregateRequest::new("a.test"))
        .await?;
    assert_eq!(aggregate.change("visitors"), Some(MetricValue::Float(1.5)));
    assert!(aggregate.response().successful());
    let timeseries = stats
        .timeseries_result(&plausible_for_rust_laravel::data::TimeseriesRequest::new("a.test"))
        .await?;
    assert_eq!(timeseries.points()[0].metric("visitors"), MetricValue::Int(2));
    assert_eq!(timeseries.response().status(), 200);
    let breakdown = stats
        .breakdown_result(&plausible_for_rust_laravel::data::BreakdownRequest::new(
            "a.test",
            "visit:source",
        ))
        .await?;
    assert_eq!(breakdown.rows()[0].metric("visitors"), MetricValue::Int(1));
    assert_eq!(breakdown.response().status(), 200);
    let query = stats.run_query(&QueryRequest::new("a.test", ["visitors"])).await?;
    assert_eq!(query.response().status(), 200);

    let visitor = plausible_for_rust_laravel::data::Visitor::new("A", "1.1.1.1");
    let events = api.events().visitor(visitor);
    let http = client::fake().with("*", client::response().status(202));
    events
        .event("Click", "https://a.test/")
        .site("a.test")
        .props([("a", 1), ("b", 2)])
        .send()
        .await?;
    events
        .capture_queued(CaptureEventRequest::new("a.test", "https://a.test/q"))
        .await
        .ok();
    http.assert_sent(|request| request.body().starts_with(br#"{"domain":"a.test","name":"Click""#));
    let link = api
        .shared_links()
        .create_from(&plausible_for_rust_laravel::data::CreateSharedLinkRequest::new(
            "a.test", "Board",
        ))
        .await?;
    assert_eq!(link.name, None);
    Ok(())
}

#[test]
fn filters_dates_and_sorts_build_plausible_json() {
    let browser = Filter::condition(FilterOperator::Is, Dimension::VisitBrowser, "Chrome");
    let negated = Filter::not(browser.clone());
    assert_eq!(negated.to_json(), json!(["not", ["is", "visit:browser", ["Chrome"]]]));
    let both = Filter::and([browser.clone(), Filter::condition("is", "visit:os", vec![1, 2])]);
    assert_eq!(
        both.to_json(),
        json!(["and", [["is", "visit:browser", ["Chrome"]], ["is", "visit:os", [1, 2]]]])
    );
    let raw = Filter::from(json!(["has_done", ["is", "event:goal", ["Signup"]]]));
    assert_eq!(raw.to_json()[0], "has_done");
    let slice: &[&str] = &["a", "b"];
    assert_eq!(Filter::condition("is", "x", slice).to_json()[2], json!(["a", "b"]));
    assert_eq!(Filter::condition("is", "x", 7_i64).to_json()[2], json!([7]));
    assert_eq!(Filter::condition("is", "x", true).to_json()[2], json!([true]));

    assert_eq!(
        DateRange::from((date(2026, 1, 1), date(2026, 1, 2))).to_json(),
        json!(["2026-01-01", "2026-01-02"])
    );
    assert_eq!(DateRange::from("30d".to_owned()).to_json(), json!("30d"));
    assert_eq!(DateRange::from(Period::Month).to_json(), json!("month"));
    assert_eq!(OrderBy::asc("visitors").to_json(), json!(["visitors", "asc"]));
    let include = plausible_for_rust_laravel::data::Include::new()
        .comparisons(json!({"mode": "previous_period"}))
        .option("custom", 1);
    assert!(!include.is_empty());
    assert_eq!(
        include.to_json(),
        json!({"comparisons": {"mode": "previous_period"}, "custom": 1})
    );
}

#[test]
fn values_responses_and_revenue() {
    assert!((MetricValue::Int(3).as_f64() - 3.0).abs() < f64::EPSILON);
    assert_eq!(MetricValue::Float(1.5).as_i64(), None);
    assert_eq!(MetricValue::Int(3).as_i64(), Some(3));
    assert_eq!(MetricValue::Float(1.5).to_string(), "1.5");
    assert_eq!(MetricValue::Int(3).to_string(), "3");
    assert_eq!(MetricValue::from_json(&json!("3")), None);

    let response = ApiResponse::new(503, http::HeaderMap::new(), r#"{"a":1}"#);
    assert!(!response.successful());
    assert_eq!(response.text(), r#"{"a":1}"#);
    assert_eq!(response.json_as::<Value>().unwrap(), json!({"a": 1}));
    assert!(!format!("{response:?}").contains(r#""a""#));

    let revenue = Revenue::of("12.99", "eur").unwrap();
    assert_eq!(revenue.currency(), "EUR");
    assert_eq!(revenue.decimal(), "12.99");
    assert_eq!(revenue.amount().to_decimal(), "12.99");
    let wire = serde_json::to_value(&revenue).unwrap();
    assert_eq!(wire, json!({"currency": "EUR", "amount": "12.99"}));
    let back: Revenue = serde_json::from_value(wire).unwrap();
    assert_eq!(back, revenue);
    assert!(serde_json::from_value::<Revenue>(json!({"currency": "XYZ", "amount": "1"})).is_err());

    let event = CaptureEventRequest::new("a.test", "https://a.test/").revenue(revenue);
    let queued: CaptureEventRequest = serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();
    assert_eq!(queued, event);
}

#[test]
fn enums_read_and_print_their_wire_values() {
    assert_eq!("visitors".parse::<Metric>(), Ok(Metric::Visitors));
    assert!("nope".parse::<Metric>().unwrap_err().contains("is not one of"));
    assert_eq!(Interval::Month.to_string(), "month");
    assert_eq!(GoalType::Event.as_ref(), "event");
    assert_eq!(Property::custom("plan"), "event:props:plan");
    assert_eq!(Dimension::custom("plan"), "event:props:plan");
    // Outside an application the headline is the readable name.
    assert_eq!(Property::VisitSource.readable(), "Visit Source");
    assert_eq!(Dimension::VisitBrowser.readable(), "Visit Browser");
    assert_eq!(Period::SevenDays.readable(), "Seven Days");
    assert!(Metric::ALL.contains(&Metric::BounceRate));
    assert_eq!(serde_json::to_value(Period::All).unwrap(), json!("all"));
    assert_eq!(
        serde_json::from_value::<Interval>(json!("date")).unwrap(),
        Interval::Date
    );
}
