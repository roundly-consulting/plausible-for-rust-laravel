//! The PHP twin's contract fixtures, replayed: every outgoing request, the typed results, every
//! error message, the health check and the tracking-script tag.

mod common;

use std::future::Future;

use common::{golden, number, php};
use laravel::http::client::{self, HttpFake};
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use money_for_rust_laravel::{Currency, CurrencyRegistry};
use plausible_for_rust_laravel::data::{
    AggregateRequest, AggregateResult, ApiResponse, BreakdownRequest, BreakdownResult, CaptureEventRequest,
    CreateGoalRequest, CreateSiteRequest, DateRange, Filter, GoalId, GoalResult, HealthResult, Include, OrderBy,
    QueryRequest, QueryResult, Revenue, SharedLinkResult, SiteResult, TimeseriesRequest, TimeseriesResult,
    UpdateSiteRequest,
};
use plausible_for_rust_laravel::enums::{Dimension, FilterOperator, Interval, Metric, Period, Property};
use plausible_for_rust_laravel::{PlausibleError, PlausibleServiceProvider, plausible};
use serde_json::{Map, Value, json};

/// What a request looks like in the goldens: the method, URL, credential and visitor headers,
/// and the JSON body.
fn recorded(http: &HttpFake, from: usize) -> Vec<Value> {
    http.sent()
        .into_iter()
        .skip(from)
        .map(|request| {
            let mut headers = Map::new();
            let forwarded = request.header("X-Forwarded-For").is_some();
            for name in ["Authorization", "User-Agent", "X-Forwarded-For"] {
                if name == "User-Agent" && !forwarded {
                    continue;
                }
                if let Some(value) = request.header(name) {
                    headers.insert(name.to_owned(), Value::String(value.to_owned()));
                }
            }
            let body = if request.body().is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(request.body()).unwrap()
            };
            json!({
                "method": request.method().as_str(),
                "url": request.url(),
                "headers": headers,
                "body": body,
            })
        })
        .collect()
}

async fn scenario<F, T>(http: &HttpFake, expected: &Value, name: &str, run: F)
where
    F: Future<Output = Result<T, PlausibleError>>,
{
    let from = http.sent().len();
    if let Err(error) = run.await {
        panic!("{name}: {error}");
    }
    assert_eq!(Value::Array(recorded(http, from)), expected[name], "{name}");
}

fn canned() -> HttpFake {
    client::fake().with("*", client::response().json(json!({"results": []})))
}

// One replay of the PHP scenario list, in its order.
#[allow(clippy::too_many_lines)]
#[laravel::test(app = common::create)]
async fn every_outgoing_request_matches_php(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let golden = golden("requests.json");
    let http = canned();
    let api = plausible().await?;
    let stats = api.stats();
    let events = api.events();
    let jan = (date(2026, 1, 1), date(2026, 1, 31));

    scenario(&http, &golden, "stats.realtime", stats.realtime("example.com")).await;
    scenario(
        &http,
        &golden,
        "stats.aggregate.defaults",
        stats.aggregate(&AggregateRequest::new("example.com")),
    )
    .await;
    let full = AggregateRequest::new("example.com")
        .metrics([Metric::Visitors.as_str(), "pageviews", Metric::BounceRate.as_str()])
        .filters(["event:page==/blog", "visit:browser==Chrome|Firefox"])
        .period("custom")
        .start(jan.0)
        .end(jan.1)
        .compare(true);
    scenario(&http, &golden, "stats.aggregate.full", stats.aggregate(&full)).await;
    let year = AggregateRequest::new("example.com").period(Period::Year);
    scenario(&http, &golden, "stats.aggregate.year", stats.aggregate(&year)).await;
    let anchor = AggregateRequest::new("example.com")
        .period(Period::Month)
        .start(date(2024, 1, 1));
    scenario(&http, &golden, "stats.aggregate.month_anchor", stats.aggregate(&anchor)).await;
    let open = AggregateRequest::new("example.com")
        .period("custom")
        .start(date(2026, 2, 1));
    scenario(&http, &golden, "stats.aggregate.open_custom", stats.aggregate(&open)).await;
    let bare = AggregateRequest::new("example.com").period(Period::Custom);
    scenario(
        &http,
        &golden,
        "stats.aggregate.custom_without_dates",
        stats.aggregate(&bare),
    )
    .await;
    let spaces = AggregateRequest::new("ex ample.com").filters(["event:props:plan==a b~c*d&e=f+g"]);
    scenario(&http, &golden, "stats.aggregate.spaces", stats.aggregate(&spaces)).await;

    scenario(
        &http,
        &golden,
        "stats.timeseries.defaults",
        stats.timeseries(&TimeseriesRequest::new("example.com")),
    )
    .await;
    let month = TimeseriesRequest::new("example.com")
        .metrics(["visitors", Metric::Pageviews.as_str()])
        .filters(["visit:country==SK"])
        .interval(Interval::Month)
        .period(Period::SixMonths);
    scenario(&http, &golden, "stats.timeseries.month", stats.timeseries(&month)).await;
    let day = TimeseriesRequest::new("example.com")
        .interval("day")
        .period(Period::Year);
    scenario(&http, &golden, "stats.timeseries.day_alias", stats.timeseries(&day)).await;

    let breakdown = BreakdownRequest::new("example.com", Property::VisitSource);
    scenario(&http, &golden, "stats.breakdown.defaults", stats.breakdown(&breakdown)).await;
    let custom = BreakdownRequest::new("example.com", Property::custom("plan"))
        .metrics([Metric::Visitors, Metric::ConversionRate])
        .filters(["event:goal==Signup"])
        .interval(Interval::Date)
        .period(Period::SevenDays)
        .page(3)
        .per_page(50);
    scenario(&http, &golden, "stats.breakdown.custom", stats.breakdown(&custom)).await;

    scenario(
        &http,
        &golden,
        "stats.query.minimal",
        stats.run_query(&QueryRequest::new("example.com", ["visitors"])),
    )
    .await;
    let query = QueryRequest::new("example.com", [Metric::Visitors.as_str(), "bounce_rate"])
        .date_range(DateRange::Between("2026-01-01".into(), "2026-01-31".into()))
        .dimensions([Dimension::EventPage.as_str().to_owned(), Dimension::custom("plan")])
        .filters([
            Filter::condition("is", "visit:browser", ["Chrome"]),
            Filter::or([
                Filter::condition("is", "visit:os", ["Linux"]),
                Filter::condition("contains", "event:page", ["/blog"]),
            ]),
        ])
        .order_by([OrderBy::desc("visitors"), OrderBy::asc("event:page")])
        .include(Include::new().imports(true).total_rows(true))
        .limit(50)
        .offset(100);
    scenario(&http, &golden, "stats.query.full", stats.run_query(&query)).await;
    let period = QueryRequest::new("example.com", [Metric::Visits]).date_range(Period::All);
    scenario(&http, &golden, "stats.query.period", stats.run_query(&period)).await;
    let offset = QueryRequest::new("example.com", ["visitors"])
        .date_range("7d")
        .offset(20);
    scenario(&http, &golden, "stats.query.offset_only", stats.run_query(&offset)).await;

    let fluent = || stats.for_site("example.com");
    let where_or = fluent()
        .metrics([Metric::Visitors, Metric::Pageviews])
        .where_(Dimension::VisitBrowser, FilterOperator::Is, "Chrome")
        .or_where(Dimension::VisitBrowser, FilterOperator::Is, ["Firefox", "Safari"])
        .or_where("visit:os", "is", "Linux")
        .where_(Property::EventPage, FilterOperator::Contains, ["/blog"])
        .filter_v2(json!(["is_not", "visit:country", ["US"]]))
        .filter("visit:device==Desktop")
        .dimensions([Dimension::TimeDay.as_str(), "visit:source"])
        .order_by([OrderBy::desc("visitors")])
        .include(Include::new().time_labels(true))
        .last_7_days()
        .page(2);
    scenario(&http, &golden, "fluent.where_or", where_or.run()).await;
    let or_first = fluent().or_where(Dimension::VisitBrowser, "is", "Chrome");
    scenario(&http, &golden, "fluent.or_first", or_first.run()).await;
    scenario(
        &http,
        &golden,
        "fluent.since",
        fluent().since(date(2026, 3, 1)).aggregate(),
    )
    .await;
    scenario(
        &http,
        &golden,
        "fluent.since_run",
        fluent().since(date(2026, 3, 1)).run(),
    )
    .await;
    scenario(&http, &golden, "fluent.yesterday_run", fluent().yesterday().run()).await;
    scenario(&http, &golden, "fluent.last_month", fluent().last_month().timeseries()).await;
    scenario(&http, &golden, "fluent.this_year", fluent().this_year().aggregate()).await;
    scenario(&http, &golden, "fluent.this_year_run", fluent().this_year().run()).await;
    scenario(&http, &golden, "fluent.all_time_run", fluent().all_time().run()).await;
    scenario(
        &http,
        &golden,
        "fluent.today",
        fluent().today().compare(true).aggregate(),
    )
    .await;
    scenario(&http, &golden, "fluent.shortcuts", async {
        fluent().last_30_days().aggregate().await?;
        fluent().last_6_months().aggregate().await?;
        fluent().last_12_months().aggregate().await?;
        fluent().this_month().aggregate().await
    })
    .await;
    scenario(
        &http,
        &golden,
        "fluent.custom_without_dates_run",
        fluent().period("custom").run(),
    )
    .await;
    scenario(&http, &golden, "fluent.per_page_run", fluent().per_page(25).run()).await;
    let cleared = fluent().between(jan.0, jan.1).last_30_days();
    scenario(&http, &golden, "fluent.period_clears_range", cleared.aggregate()).await;
    let kept = fluent().between(jan.0, jan.1).period(Period::Custom);
    scenario(&http, &golden, "fluent.custom_keeps_range", kept.timeseries()).await;
    let paged = fluent()
        .property(Property::VisitCountry)
        .interval(Interval::Month)
        .page(2)
        .per_page(10)
        .filter("visit:device==Mobile");
    scenario(&http, &golden, "fluent.breakdown", paged.breakdown()).await;
    let browser = fluent().property("visit:browser");
    scenario(
        &http,
        &golden,
        "fluent.breakdown_property_argument",
        browser.breakdown(),
    )
    .await;
    scenario(&http, &golden, "fluent.realtime", fluent().realtime()).await;

    let linux = events
        .clone()
        .set_visitor("Mozilla/5.0 (X11; Linux x86_64)", "203.0.113.7");
    scenario(
        &http,
        &golden,
        "events.pageview",
        linux.pageview("https://example.com/blog", Some("example.com")),
    )
    .await;
    let signup = CaptureEventRequest::new("example.com", "https://example.com/signup?plan=pro")
        .name("Signup")
        .referrer("https://news.example.org/")
        .prop("plan", "pro")
        .prop("seats", 3)
        .prop("trial", true)
        .prop("path", "/a/b")
        .prop("name", "Žltá ľalia")
        .revenue(Revenue::of("12.99", "EUR")?)
        .interactive(false);
    let agent = events.clone().set_visitor("Agent/1.0", "2001:db8::1");
    scenario(&http, &golden, "events.full", agent.capture(&signup)).await;
    let a = events.clone().set_visitor("A", "1.1.1.1");
    scenario(&http, &golden, "events.revenue_exponents", async {
        let paid = |revenue| {
            a.event("Paid", "https://example.com/")
                .revenue(revenue)
                .site("example.com")
        };
        paid(Revenue::of("1.5", "BHD")?).send().await?;
        paid(Revenue::of("-3", "usd")?).send().await?;
        paid(Revenue::of("0.10", "EUR")?).interactive(true).send().await
    })
    .await;
    let many = events.clone().set_visitor("A", "10.0.0.1");
    let batch = [
        CaptureEventRequest::new("a.test", "https://a.test/"),
        CaptureEventRequest::new("b.test", "https://b.test/x").name("Click"),
    ];
    scenario(&http, &golden, "events.capture_many", many.capture_many(batch)).await;

    let sites = api.sites();
    let create = CreateSiteRequest::new("new.example.com").timezone("Europe/Bratislava");
    scenario(&http, &golden, "sites.create", sites.create(&create)).await;
    let utc = CreateSiteRequest::new("new.example.com");
    scenario(&http, &golden, "sites.create_default_timezone", sites.create(&utc)).await;
    scenario(&http, &golden, "sites.delete", sites.delete("example.com/blog")).await;
    scenario(&http, &golden, "sites.get", sites.get("example.com")).await;
    // Laravel Rust's client would resolve `.`/`..` as relative segments, so they are refused
    // before sending; the third id goes out as PHP sends it.
    let from = http.sent().len();
    for dots in ["..", "."] {
        let error = sites.get(dots).await.unwrap_err();
        assert!(
            matches!(error, PlausibleError::DotSegment { ref id } if id == dots),
            "{error}"
        );
    }
    sites.get("a?b#c d").await?;
    let dot_golden = golden["sites.get_dot_segments"].as_array().unwrap();
    assert_eq!(recorded(&http, from), dot_golden[2..].to_vec());
    let update = UpdateSiteRequest::new("old.example.com", "new.example.com");
    scenario(&http, &golden, "sites.update", sites.update(&update)).await;

    let goals = api.goals();
    scenario(
        &http,
        &golden,
        "goals.create_event",
        goals.create(&CreateGoalRequest::event("example.com", "Signup")),
    )
    .await;
    scenario(
        &http,
        &golden,
        "goals.create_page",
        goals.create(&CreateGoalRequest::page("example.com", "/pricing")),
    )
    .await;
    let raw = CreateGoalRequest::new("example.com", "event")
        .event_name("Signup")
        .page_path("/x");
    scenario(&http, &golden, "goals.create_raw", goals.create(&raw)).await;
    scenario(&http, &golden, "goals.delete", async {
        goals.delete("example.com", 42).await?;
        goals.delete("example.com", "a/b?c").await
    })
    .await;
    scenario(
        &http,
        &golden,
        "shared_links.create",
        api.shared_links().create("example.com", "Public dashboard"),
    )
    .await;
    Ok(())
}

#[laravel::test(app = common::create_with_site)]
async fn requests_with_a_default_site_match_php(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let golden = golden("requests.json");
    let http = canned();
    let api = plausible().await?;
    scenario(&http, &golden, "fluent.default_site", api.stats().query().aggregate()).await;
    let visitor = api.events().set_visitor("Agent/1.0", "198.51.100.2");
    let purchase = visitor
        .event("Purchase", "https://default.test/checkout")
        .prop("order", "A-1")
        .revenue(Revenue::of(1000, "jpy")?)
        .referrer("https://ref.test/");
    scenario(&http, &golden, "events.event_helper", purchase.send()).await;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn paginated_lists_follow_the_cursor_as_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("requests.json");
    for (name, key) in [("sites.list", "sites"), ("goals.list", "goals")] {
        let http = client::fake().with(
            "*",
            client::sequence()
                .push(json!({key: [{"id": 1}], "meta": {"after": "cursor-1"}}))
                .push(json!({key: [{"id": 2}], "meta": {"after": "cursor-2"}}))
                .push(json!({key: [{"id": 3}], "meta": {"after": "cursor-1"}})),
        );
        let api = plausible().await?;
        let rows = if key == "sites" {
            api.sites()
                .list()
                .await?
                .into_iter()
                .map(|site| site.data)
                .collect::<Vec<_>>()
        } else {
            api.goals()
                .list("example.com")
                .await?
                .into_iter()
                .map(|goal| goal.data)
                .collect()
        };
        assert_eq!(rows, vec![json!({"id": 1}), json!({"id": 2}), json!({"id": 3})]);
        assert_eq!(Value::Array(recorded(&http, 0)), golden[name], "{name}");
    }
    Ok(())
}

fn response(body: &str) -> ApiResponse {
    ApiResponse::new(200, http::HeaderMap::new(), body.to_owned())
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/{name}", common::DIR)).unwrap()
}

// One replay of the PHP scenario lists, in their order; the parsers are sync.
#[allow(clippy::too_many_lines, clippy::unused_async)]
#[laravel::test(app = common::create)]
async fn typed_results_match_php(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let golden = golden("results.json");

    let aggregates = [
        ("recorded", fixture("aggregate.json")),
        (
            "floats",
            r#"{"results":{"bounce_rate":{"value":41.5,"change":-2.0},"visitors":{"value":3,"change":null},"views_per_visit":{"value":1.0}}}"#.to_owned(),
        ),
        ("missing_value", r#"{"results":{"visitors":{"change":5}}}"#.to_owned()),
        ("not_an_object", r#"{"results":"nope"}"#.to_owned()),
        ("empty", String::new()),
        ("invalid_json", r#"{"results":"#.to_owned()),
    ];
    for (name, body) in aggregates {
        let result = AggregateResult::from_response(response(&body));
        let mut metrics = Map::new();
        for metric in ["visitors", "bounce_rate", "views_per_visit", "pageviews", "unknown"] {
            metrics.insert(
                metric.to_owned(),
                json!({
                    "has": result.has(metric),
                    "metric": number(result.metric(metric)),
                    "change": result.change(metric).map_or(Value::Null, number),
                }),
            );
        }
        let collect: Map<String, Value> = result
            .collect()
            .into_iter()
            .map(|(name, value)| (name, number(value)))
            .collect();
        let actual = json!({"collect": php(Value::Object(collect)), "metrics": metrics});
        assert_eq!(actual, golden["aggregate"][name], "aggregate {name}");
    }

    let timeseries = [
        (
            "recorded",
            r#"{"results":[{"date":"2023-01-03","visitors":0,"pageviews":4},{"date":"2023-01-04","visitors":2,"bounce_rate":33.3}]}"#,
        ),
        ("month", r#"{"results":[{"date":"2025-10-01","visitors":120}]}"#),
        (
            "datetime",
            r#"{"results":[{"date":"2026-03-14 13:00:00","visitors":1}]}"#,
        ),
        ("missing_date", r#"{"results":[{"visitors":5}]}"#),
        (
            "mixed_rows",
            r#"{"results":[1,"x",{"date":"2023-01-03","visitors":7}]}"#,
        ),
        ("not_a_list", r#"{"results":{"x":1}}"#),
    ];
    for (name, body) in timeseries {
        let result = TimeseriesResult::from_response(response(body))?;
        let points: Vec<Value> = result
            .points()
            .iter()
            .map(|point| {
                let metrics: Map<String, Value> = point
                    .metrics
                    .iter()
                    .map(|(key, value)| {
                        let metric =
                            plausible_for_rust_laravel::data::MetricValue::from_json(value).map_or(Value::Null, number);
                        (key.clone(), metric)
                    })
                    .collect();
                json!({
                    "date": point.date.strftime("%Y-%m-%d %H:%M:%S").to_string(),
                    "metrics": php(Value::Object(metrics)),
                    "visitors": number(point.metric("visitors")),
                    "missing": number(point.metric(Metric::ScrollDepth)),
                })
            })
            .collect();
        assert_eq!(Value::Array(points), golden["timeseries"][name], "timeseries {name}");
    }

    let breakdowns = [
        ("recorded", fixture("breakdown.json")),
        (
            "metrics",
            r#"{"results":[{"source":"Google","visitors":10,"bounce_rate":55.5},{"source":"","visitors":"7"}]}"#
                .to_owned(),
        ),
        (
            "mixed_rows",
            r#"{"results":[null,{"page":"/x","visitors":1}]}"#.to_owned(),
        ),
        ("empty", "{}".to_owned()),
    ];
    for (name, body) in breakdowns {
        let rows: Vec<Value> = BreakdownResult::from_response(response(&body))
            .rows()
            .iter()
            .map(|row| {
                let data: Map<String, Value> = row
                    .data
                    .iter()
                    .map(|(key, value)| {
                        let value = match value {
                            Value::String(_) => value.clone(),
                            other => plausible_for_rust_laravel::data::MetricValue::from_json(other)
                                .map_or(Value::Null, number),
                        };
                        (key.clone(), value)
                    })
                    .collect();
                json!({
                    "data": php(Value::Object(data)),
                    "visitors": number(row.metric(Metric::Visitors)),
                    "bounce_rate": number(row.metric("bounce_rate")),
                    "source": row.get("source").cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        assert_eq!(Value::Array(rows), golden["breakdown"][name], "breakdown {name}");
    }

    let queries = [
        ("recorded", fixture("query.json")),
        (
            "ragged",
            r#"{"results":[{"metrics":[1],"dimensions":[]},{"metrics":"x"},7,{"dimensions":["a","b"]}],"meta":[],"query":"nope"}"#.to_owned(),
        ),
        ("empty", "{}".to_owned()),
    ];
    for (name, body) in queries {
        let result = QueryResult::from_response(response(&body));
        let rows: Vec<Value> = result
            .rows()
            .iter()
            .map(|row| {
                let metrics: Vec<Value> = row
                    .metrics
                    .iter()
                    .map(|value| {
                        plausible_for_rust_laravel::data::MetricValue::from_json(value).map_or(Value::Null, number)
                    })
                    .collect();
                json!({
                    "metrics": metrics,
                    "dimensions": row.dimensions,
                    "metric_0": number(row.metric(0)),
                    "metric_1": number(row.metric(1)),
                    "metric_5": number(row.metric(5)),
                    "dimension_0": row.dimension(0),
                    "dimension_1": row.dimension(1),
                })
            })
            .collect();
        let actual = json!({
            "rows": rows,
            "meta": php(Value::Object(result.meta.clone())),
            "query": php(Value::Object(result.query.clone())),
        });
        assert_eq!(actual, golden["query"][name], "query {name}");
    }

    let payloads = [
        (
            "site",
            r#"{"domain":"example.com","timezone":"Europe/Bratislava","custom":1}"#,
        ),
        ("site_wrong_types", r#"{"domain":5,"timezone":null}"#),
        (
            "goal_int",
            r#"{"id":42,"goal_type":"event","event_name":"Signup","page_path":null,"display_name":"Signup"}"#,
        ),
        (
            "goal_string",
            r#"{"id":"g-1","goal_type":"page","event_name":null,"page_path":"/pricing"}"#,
        ),
        ("goal_float", r#"{"id":1.5,"goal_type":7}"#),
        (
            "shared_link",
            r#"{"name":"Public","url":"https://plausible.test/share/example.com?auth=abc"}"#,
        ),
        ("shared_link_wrong_types", r#"{"name":["x"],"url":false}"#),
        ("list", "[1,2]"),
        ("empty", ""),
    ];
    for (name, body) in payloads {
        let reply = response(body);
        let site = SiteResult::from_response(&reply);
        let goal = GoalResult::from_response(&reply);
        let link = SharedLinkResult::from_response(&reply);
        let id = match &goal.id {
            Some(GoalId::Int(id)) => json!(id),
            Some(GoalId::String(id)) => json!(id),
            None => Value::Null,
        };
        let actual = json!({
            "site": {"domain": site.domain, "timezone": site.timezone, "data": php(site.data)},
            "goal": {"id": id, "goal_type": goal.goal_type, "event_name": goal.event_name, "page_path": goal.page_path, "data": php(goal.data)},
            "shared_link": {"name": link.name, "url": link.url, "data": php(link.data)},
        });
        assert_eq!(actual, golden["payloads"][name], "payload {name}");
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn realtime_deletions_and_lists_read_bodies_as_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("results.json");
    let api = plausible().await?;
    for case in golden["realtime"].as_array().unwrap() {
        let body = case["body"].as_str().unwrap();
        let _http = client::fake().with("*", client::response().body(body.to_owned()));
        assert_eq!(
            json!(api.stats().realtime("example.com").await?),
            case["visitors"],
            "{body:?}"
        );
    }
    for case in golden["deleted"].as_array().unwrap() {
        let body = case["body"].as_str().unwrap();
        let _http = client::fake().with("*", client::response().body(body.to_owned()));
        assert_eq!(
            json!(api.sites().delete("example.com").await?),
            case["site"],
            "{body:?}"
        );
        assert_eq!(
            json!(api.goals().delete("example.com", 1).await?),
            case["goal"],
            "{body:?}"
        );
    }
    for case in golden["lists"].as_array().unwrap() {
        let body = case["body"].as_str().unwrap();
        let http = client::fake().with("*", client::response().body(body.to_owned()));
        let domains: Vec<Option<String>> = api.sites().list().await?.into_iter().map(|site| site.domain).collect();
        assert_eq!(json!(domains), case["domains"], "{body:?}");
        assert_eq!(json!(http.sent().len()), case["requests"], "{body:?}");
    }
    Ok(())
}

fn with_points() -> Application {
    common::configure()
        .with_config(|config, _| {
            let mut registry = CurrencyRegistry::default();
            registry
                .register(
                    Currency::custom("PTS", 0, Some("Loyalty points"), Some("pts")).unwrap(),
                    false,
                )
                .unwrap();
            config.set(registry);
        })
        .create()
}

#[laravel::test(app = with_points)]
async fn every_error_message_matches_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("errors.json");
    let check = |name: &str, error: PlausibleError| assert_eq!(json!(error.to_string()), golden[name], "{name}");
    let fails = |result: Result<Vec<(String, String)>, PlausibleError>| result.unwrap_err();

    check("missing_url", PlausibleError::MissingUrl);
    check("missing_key", PlausibleError::MissingKey);
    check("missing_site", PlausibleError::MissingSite);
    check("missing_property", PlausibleError::MissingProperty);
    check("visitor_required", PlausibleError::VisitorRequired);
    check("all_time_on_v1", PlausibleError::AllTimeOnV1);
    check(
        "timeseries_interval",
        fails(
            TimeseriesRequest::new("example.com")
                .interval(Interval::Hour)
                .to_query(),
        ),
    );
    check(
        "timeseries_interval_week",
        fails(TimeseriesRequest::new("example.com").interval("week").to_query()),
    );
    check(
        "site_timezone",
        UpdateSiteRequest::try_new("a.test", Some("b.test".into()), Some("UTC")).unwrap_err(),
    );
    check(
        "empty_site_update",
        UpdateSiteRequest::try_new("a.test", None, None).unwrap_err(),
    );
    check("revenue_custom_currency", Revenue::of("1", "PTS").unwrap_err());
    check("revenue_unknown_currency", Revenue::of("1", "XYZ").unwrap_err());
    check("revenue_invalid_currency", Revenue::of("1", "eu").unwrap_err());
    check("revenue_too_precise", Revenue::of("1.234", "EUR").unwrap_err());
    check("revenue_not_a_number", Revenue::of("abc", "EUR").unwrap_err());
    check(
        "rate_limit_exceeded",
        PlausibleError::RateLimitExceeded {
            key: "plausible:stats:app:plausible.test".into(),
            retry_after_seconds: 5,
        },
    );

    let api = plausible().await?;
    let failures = [
        ("request_401", 401, r#"{"error":"Invalid API key or site ID. Please make sure you're using a valid API key with access to the site you've requested."}"#.to_owned()),
        ("request_404_empty", 404, String::new()),
        ("request_500_short", 500, "Internal Server Error".to_owned()),
        ("request_429_unicode", 429, r#"{"error":"Príliš veľa požiadaviek — skúste to neskôr, prosím, o chvíľu znova."}"#.to_owned()),
        ("request_400_exact", 400, "x".repeat(120)),
        ("request_400_long", 400, "y".repeat(121)),
    ];
    for (name, status, body) in failures {
        let _http = client::fake().with("*", client::response().status(status).body(body));
        check(
            name,
            api.stats()
                .aggregate(&AggregateRequest::new("example.com"))
                .await
                .unwrap_err(),
        );
    }
    let _http = canned();
    check(
        "visitor_missing_capture",
        api.events()
            .capture(&CaptureEventRequest::new("a.test", "https://a.test/"))
            .await
            .unwrap_err(),
    );
    check(
        "pageview_without_site",
        api.events()
            .set_visitor("A", "1.1.1.1")
            .pageview("https://a.test/", None)
            .await
            .unwrap_err(),
    );
    check(
        "breakdown_without_property",
        api.stats().for_site("a.test").breakdown().await.unwrap_err(),
    );
    check(
        "fluent_without_site",
        api.stats().query().aggregate().await.unwrap_err(),
    );
    check(
        "all_time_aggregate",
        api.stats().for_site("a.test").all_time().aggregate().await.unwrap_err(),
    );
    Ok(())
}

#[laravel::test(app = common::create_without_key)]
async fn a_missing_key_fails_as_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("errors.json");
    let error = plausible().await?.stats().realtime("a.test").await.unwrap_err();
    assert_eq!(json!(error.to_string()), golden["stats_without_key"]);
    Ok(())
}

#[laravel::test(app = common::create_unconfigured)]
async fn a_blank_url_fails_as_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("errors.json");
    let api = plausible().await?;
    let error = api
        .events()
        .set_visitor("A", "1.1.1.1")
        .pageview("https://a.test/", Some("a.test"))
        .await
        .unwrap_err();
    assert_eq!(json!(error.to_string()), golden["events_without_url"]);
    Ok(())
}

fn health_json(health: &HealthResult) -> Value {
    json!({
        "has_url": health.has_url,
        "has_key": health.has_key,
        "reachable": health.reachable,
        "authorized": health.authorized,
        "status": health.status,
        "message": health.message,
        "configured": health.is_configured(),
        "ok": health.ok(),
    })
}

#[laravel::test(app = common::create)]
async fn the_health_check_matches_php(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("health.json");
    let cases = golden.as_array().unwrap();
    let api = plausible().await?;
    let mut index = 0;
    for status in [200_u16, 204, 401, 402, 403, 404, 418, 429, 500, 503] {
        for site in [Some("example.com"), None] {
            let http = client::fake().with("*", client::response().status(status).body("{}"));
            let health = api.health(site).await;
            let case = &cases[index];
            assert_eq!(Value::Array(recorded(&http, 0)), case["requests"], "{case}");
            assert_eq!(health_json(&health), case["result"], "{case}");
            assert_eq!(api.ping(site).await, health.ok());
            index += 1;
        }
    }
    Ok(())
}

#[laravel::test(app = common::create_with_site)]
async fn the_health_check_uses_the_default_site(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("health.json");
    let case = golden
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["site"] == "config: default.test")
        .unwrap();
    let http = client::fake().with("*", client::response().body("7"));
    let health = plausible().await?.health(None).await;
    assert_eq!(health_json(&health), case["result"]);
    http.assert_sent(|request| {
        request.url() == "https://plausible.test/api/v1/stats/realtime/visitors?site_id=default.test"
    });
    Ok(())
}

#[laravel::test(app = common::create_without_key)]
async fn the_health_check_reports_a_missing_key(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("health.json");
    let case = golden
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["site"] == "no key")
        .unwrap();
    let http = client::fake();
    assert_eq!(health_json(&plausible().await?.health(None).await), case["result"]);
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = common::create_unconfigured)]
async fn the_health_check_reports_no_configuration(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let golden = golden("health.json");
    let case = golden
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["site"] == "no url, no key")
        .unwrap();
    assert_eq!(health_json(&plausible().await?.health(None).await), case["result"]);
    Ok(())
}

/// (case, `PLAUSIBLE_SITE`, `PLAUSIBLE_SCRIPT_DOMAIN`, `PLAUSIBLE_SCRIPT_SRC`, the argument)
type ScriptCase<'a> = (
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

#[tokio::test]
async fn the_script_tag_matches_php() {
    let golden = golden("script.json");
    let cases: [ScriptCase<'_>; 10] = [
        ("domain_argument", None, None, None, Some("example.com")),
        ("site_fallback", Some("site.test"), None, None, None),
        ("script_domain_wins", Some("site.test"), Some("script.test"), None, None),
        (
            "argument_wins",
            Some("site.test"),
            Some("script.test"),
            None,
            Some("argument.test"),
        ),
        (
            "custom_src",
            Some("site.test"),
            None,
            Some("https://stats.example.com/js/script.tagged-events.js"),
            None,
        ),
        (
            "escaping",
            None,
            None,
            Some("https://x.test/s.js?a=1&b=\"2\""),
            Some("a\"b<c>&'d"),
        ),
        ("blank_script_domain", Some("site.test"), Some("   "), None, None),
        ("blank_src", Some("site.test"), None, Some(""), None),
        ("nothing", None, None, None, None),
        ("empty_argument", Some("site.test"), None, None, Some("")),
    ];
    for (name, site, script_domain, src, argument) in cases {
        let mut envs = vec![
            ("PLAUSIBLE_STATS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", "false"),
            ("PLAUSIBLE_SITES_RATELIMIT_ENABLED", "false"),
        ];
        if let Some(site) = site {
            envs.push(("PLAUSIBLE_SITE", site));
        }
        if let Some(domain) = script_domain {
            envs.push(("PLAUSIBLE_SCRIPT_DOMAIN", domain));
        }
        if let Some(src) = src {
            envs.push(("PLAUSIBLE_SCRIPT_SRC", src));
        }
        let app = testing_for_rust_laravel::app::configure(common::DIR, PlausibleServiceProvider)
            .with_envs(envs)
            .create();
        let tag = app
            .scope(async || plausible().await.unwrap().script(argument).unwrap())
            .await;
        assert_eq!(json!(tag), golden[name], "{name}");
    }
}
