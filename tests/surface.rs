//! The surfaces a host touches: the pageview middleware, `Trackable` models, the script view and
//! template function, the queued capture, and `plausible:health`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use laravel::http::client;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::view::{Html, view};
use plausible_for_rust_laravel::data::{CaptureEventRequest, Visitor};
use plausible_for_rust_laravel::{
    CaptureEventJob, PlausibleApi, PlausibleFake, TrackHook, Trackable, plausible, remember_visitor, track,
    track_pageview, track_pageview_for,
};
use serde_json::{Map, Value, json};

laravel::db::migrations!(fn fixture_migrations = "tests/migrations");

async fn page() -> Html {
    Html::raw("<p>hello</p>")
}

async fn data() -> Json<Value> {
    Json(json!({"ok": true}))
}

async fn missing() -> laravel::Result<Html> {
    Err(laravel::abort(404))
}

async fn order() -> laravel::Result<Html> {
    create!(Order { reference: "A-1" }).await?;
    Ok(page().await)
}

fn tracked() -> Application {
    common::configure()
        .with_envs([("PLAUSIBLE_SITE", "example.com"), ("PLAUSIBLE_TRACKING_QUEUE", "false")])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/page", page).middleware(track_pageview);
                route
                    .get("/docs", page)
                    .middleware(track_pageview_for("docs.test".to_owned()));
                route.get("/data", data).middleware(track_pageview);
                route.get("/missing", missing).middleware(track_pageview);
                route.post("/page", page).middleware(track_pageview);
            });
        })
        .create()
}

fn swap(app: &Application) -> Arc<PlausibleFake> {
    let fake = Arc::new(PlausibleFake::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn PlausibleApi>);
    fake
}

async fn settle(fake: &PlausibleFake, count: usize) -> Vec<CaptureEventRequest> {
    for _ in 0..200 {
        if fake.captured().len() >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    fake.captured()
}

#[laravel::test(app = tracked)]
async fn html_gets_are_tracked_as_pageviews(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    app.get("/page?b=2&a=1")
        .header("user-agent", "Agent/1.0")
        .header("referer", "https://ref.test/")
        .await
        .assert_ok();
    app.get("/docs").header("user-agent", "Agent/1.0").await.assert_ok();
    app.get("/page")
        .header("x-requested-with", "XMLHttpRequest")
        .await
        .assert_ok();
    app.get("/page").header("accept", "application/json").await.assert_ok();
    app.get("/data").await.assert_ok();
    app.get("/missing").await.assert_not_found();
    let captured = settle(&fake, 2).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let captured = if fake.captured().len() > captured.len() {
        fake.captured()
    } else {
        captured
    };
    assert_eq!(captured.len(), 2, "{captured:?}");
    let first = captured.iter().find(|event| event.site == "example.com").unwrap();
    assert_eq!(first.name, "pageview");
    assert_eq!(first.url, "http://localhost/page?a=1&b=2");
    assert_eq!(first.referrer.as_deref(), Some("https://ref.test/"));
    let docs = captured.iter().find(|event| event.site == "docs.test").unwrap();
    assert_eq!(docs.url, "http://localhost/docs");
    Ok(())
}

fn queued() -> Application {
    common::configure()
        .with_envs([("PLAUSIBLE_SITE", "example.com")])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/page", page).middleware(track_pageview);
            });
        })
        .create()
}

#[laravel::test(app = queued)]
async fn pageviews_queue_by_default_with_the_visitor(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    app.get("/page").header("user-agent", "Agent/2.0").await.assert_ok();
    for _ in 0..200 {
        if !jobs.pushed::<CaptureEventJob>().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    jobs.assert_pushed_where::<CaptureEventJob>(|pushed| {
        let job = pushed.job();
        job.user_agent == "Agent/2.0" && job.request.site == "example.com" && job.request.url == "http://localhost/page"
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_job_sends_through_the_real_client(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("*", client::response().status(202));
    let request = CaptureEventRequest::new("a.test", "https://a.test/").name("Signup");
    queue::dispatch_sync(CaptureEventJob::new(request.clone(), Visitor::new("Agent", "9.9.9.9"))).await?;
    http.assert_sent(|sent| {
        sent.url() == "https://plausible.test/api/event"
            && sent.header("User-Agent") == Some("Agent")
            && sent.header("X-Forwarded-For") == Some("9.9.9.9")
    });

    // A swapped-in fake is not used by the job, as in the PHP twin, and keeps it offline, as the
    // PHP fake's faked HTTP client does.
    let fake = swap(&app);
    queue::dispatch_sync(CaptureEventJob::new(request, Visitor::new("Agent", "9.9.9.9"))).await?;
    fake.assert_nothing_captured();
    http.assert_sent_count(1);
    Ok(())
}

/// A host model that sends events.
#[model]
pub struct Order {
    /// The key.
    pub id: i64,
    /// A reference sent as a prop.
    #[default]
    pub reference: String,
}

impl Trackable for Order {
    const PLAUSIBLE_EVENTS: &'static [(TrackHook, &'static str)] = &[
        (TrackHook::Created, "Order Placed"),
        (TrackHook::Saved, "Order Saved"),
        (TrackHook::Deleted, "Order Removed"),
    ];

    fn plausible_event_props(&self, event: &str) -> Map<String, Value> {
        let mut props = Map::new();
        props.insert("reference".to_owned(), json!(self.reference));
        props.insert("event".to_owned(), json!(event));
        props
    }
}

fn trackable() -> Application {
    common::configure()
        .with_envs([
            ("PLAUSIBLE_SITE", "shop.test"),
            ("PLAUSIBLE_TRACKING_QUEUE", "false"),
            ("PLAUSIBLE_TRACKING_USER_AGENT", "Server/1.0"),
            ("PLAUSIBLE_TRACKING_IP", "10.0.0.1"),
            ("APP_URL", "https://shop.test/"),
            (
                "DB_CONNECTION",
                &std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
            ),
            (
                "DATABASE_URL",
                &std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
            ),
        ])
        .with_migrations(fixture_migrations())
        .refresh_database()
        .with_events(|events, _| track::<Order>(events))
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/orders", order).middleware(remember_visitor);
            });
        })
        .create()
}

#[laravel::test(app = trackable)]
async fn trackable_models_send_their_events(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    let http = client::fake().with("*", client::response().status(202));
    let mut order = create!(Order { reference: "R-1" }).await?;
    let captured = settle(&fake, 2).await;
    let names: Vec<&str> = captured.iter().map(|event| event.name.as_str()).collect();
    assert_eq!(names, ["Order Placed", "Order Saved"]);
    assert_eq!(captured[0].site, "shop.test");
    assert_eq!(captured[0].url, format!("https://shop.test/orders/{}", order.id));
    assert_eq!(captured[0].props["reference"], "R-1");
    assert_eq!(captured[1].props["event"], "Order Saved");

    update!(order { reference: "R-2" }).await?;
    order.delete().await?;
    let captured = settle(&fake, 4).await;
    let names: Vec<&str> = captured.iter().skip(2).map(|event| event.name.as_str()).collect();
    assert_eq!(names, ["Order Saved", "Order Removed"]);
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = trackable)]
async fn trackable_models_capture_as_the_remembered_visitor(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("*", client::response().status(202));
    app.post("/orders")
        .header("user-agent", "Browser/1.0")
        .await
        .assert_ok();
    create!(Order { reference: "outside" }).await?;
    let sent = http.sent();
    let agents: Vec<Option<&str>> = sent.iter().map(|request| request.header("User-Agent")).collect();
    assert_eq!(agents.len(), 4, "{agents:?}");
    assert!(
        agents[..2].iter().all(|agent| *agent == Some("Browser/1.0")),
        "{agents:?}"
    );
    assert!(
        agents[2..].iter().all(|agent| *agent == Some("Server/1.0")),
        "{agents:?}"
    );
    assert!(
        sent[2..]
            .iter()
            .all(|request| request.header("X-Forwarded-For") == Some("10.0.0.1"))
    );
    Ok(())
}

fn with_views() -> Application {
    common::configure()
        .with_envs([("PLAUSIBLE_SITE", "site.test")])
        .with_services(|app| {
            app.views().namespace("host", laravel::embed!("tests/views"));
        })
        .create()
}

#[laravel::test(app = with_views)]
async fn templates_render_the_script_tag(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let html = view("host::page", laravel::view::data! {}).render()?.into_string();
    assert_eq!(
        html.trim(),
        "<head><script defer data-domain=\"site.test\" src=\"https://plausible.io/js/script.js\"></script>\
         <script defer data-domain=\"docs.test\" src=\"https://plausible.io/js/script.js\"></script></head>"
    );
    assert_eq!(
        plausible().await?.script(None)?,
        "<script defer data-domain=\"site.test\" src=\"https://plausible.io/js/script.js\"></script>"
    );
    Ok(())
}

fn health_app() -> Application {
    common::configure()
        .with_envs([("PLAUSIBLE_SITE", "example.com")])
        .create()
}

#[laravel::test(app = health_app)]
async fn the_health_command_reports_and_exits(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("*", client::response().body("4"));
    let run = app.command("plausible:health").await;
    run.assert_successful();
    let all = format!("{}{}", run.output(), run.error_output());
    for line in [
        "Plausible health check",
        "  URL configured: yes",
        "  Key configured: yes",
        "  Reachable:      yes",
        "  Key accepted:   yes",
        "  HTTP status:    200",
        "Plausible is reachable and the API key can read stats for example.com.",
    ] {
        assert!(all.contains(line), "{line:?} in {all}");
    }

    let _http = client::fake().with("*", client::response().status(401));
    let run = app.command("plausible:health --site other.test").await;
    run.assert_exit_code(1);
    let all = format!("{}{}", run.output(), run.error_output());
    assert!(all.contains("  Key accepted:   no"), "{all}");
    assert!(all.contains("  HTTP status:    401"), "{all}");
    Ok(())
}

#[laravel::test(app = common::create_unconfigured)]
async fn the_health_command_fails_without_configuration(app: Application) -> laravel::Result<()> {
    let run = app.command("plausible:health").await;
    run.assert_exit_code(1);
    let all = format!("{}{}", run.output(), run.error_output());
    assert!(all.contains("  URL configured: no"), "{all}");
    assert!(!all.contains("HTTP status"), "{all}");
    Ok(())
}
