//! The fake: recorded calls, canned answers and the PHP twin's assertion messages.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use laravel::queue;
use laravel::testing::prelude::*;
use plausible_for_rust_laravel::data::{
    AggregateRequest, CaptureEventRequest, CreateGoalRequest, CreateSiteRequest, GoalId, TimeseriesRequest,
    UpdateSiteRequest,
};
use plausible_for_rust_laravel::enums::Interval;
use plausible_for_rust_laravel::{
    CaptureEventJob, PlausibleApi, PlausibleError, PlausibleFake, RecordedQuery, plausible,
};

fn fails(message: &str, assertion: impl FnOnce()) {
    let panic = catch_unwind(AssertUnwindSafe(assertion)).expect_err(message);
    let text = panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
        .unwrap_or_default();
    assert!(text.contains(message), "{text:?} does not contain {message:?}");
}

fn swap(app: &Application) -> Arc<PlausibleFake> {
    let fake = Arc::new(PlausibleFake::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn PlausibleApi>);
    fake
}

// The assertions are sync; laravel::test runs async tests.
#[allow(clippy::unused_async)]
#[laravel::test(app = common::create)]
async fn an_untouched_fake_fails_every_positive_assertion(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    fake.assert_nothing_captured();
    fake.assert_nothing_queried();
    fake.assert_event_not_captured(None);
    fake.assert_site_not_created(None);
    fake.assert_site_not_deleted(None);
    fake.assert_site_not_updated(None);
    fake.assert_goal_not_created(None);
    fake.assert_goal_not_deleted(None, None);
    fake.assert_shared_link_not_created(None);
    fake.assert_event_captured_count(0);
    fails("Expected an event to be captured, but none were.", || {
        fake.assert_event_captured(None);
    });
    fails("Expected a captured event matching the callback, but none did.", || {
        fake.assert_event_captured(Some(&|_| true));
    });
    fails("Expected [1] events to be captured.", || {
        fake.assert_event_captured_count(1);
    });
    fails("Expected a stats query, but none were made.", || {
        fake.assert_queried(None);
    });
    fails("Expected a stats query matching the callback, but none did.", || {
        fake.assert_queried(Some(&|_| true));
    });
    fails("Expected a site to be created, but none were.", || {
        fake.assert_site_created(None);
    });
    fails("Expected site [a.test] to be created, but it was not.", || {
        fake.assert_site_created(Some("a.test"));
    });
    fails("Expected site [a.test] to be deleted, but it was not.", || {
        fake.assert_site_deleted("a.test");
    });
    fails("Expected site [a.test] to be updated, but it was not.", || {
        fake.assert_site_updated("a.test");
    });
    fails("Expected a goal to be created, but none were.", || {
        fake.assert_goal_created(None);
    });
    fails("Expected a goal to be created for site [a.test], but none was.", || {
        fake.assert_goal_created(Some("a.test"));
    });
    fails(
        "Expected goal [7] on site [a.test] to be deleted, but it was not.",
        || {
            fake.assert_goal_deleted("a.test", 7);
        },
    );
    fails("Expected a shared link to be created, but none were.", || {
        fake.assert_shared_link_created(None);
    });
    fails(
        "Expected a shared link to be created for site [a.test], but none was.",
        || {
            fake.assert_shared_link_created(Some("a.test"));
        },
    );
    Ok(())
}

// Every recorded call and every assertion, in one app.
#[allow(clippy::too_many_lines)]
#[laravel::test(app = common::create)]
async fn the_fake_records_every_call(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    let jobs = queue::fake();
    let api = plausible().await?;

    assert_eq!(api.stats().realtime("a.test").await?, 0);
    api.stats().for_site("a.test").last_7_days().aggregate().await?;
    api.stats().for_site("a.test").timeseries().await?;
    api.stats()
        .for_site("a.test")
        .property("visit:source")
        .breakdown()
        .await?;
    let rows = api.stats().for_site("a.test").run().await?;
    assert_eq!(rows.rows(), []);
    let kinds: Vec<&str> = fake.queries().iter().map(RecordedQuery::kind).collect();
    assert_eq!(kinds, ["realtime", "aggregate", "timeseries", "breakdown", "query"]);
    fake.assert_queried(Some(
        &|query| matches!(query, RecordedQuery::Aggregate(request) if request.period == "7d"),
    ));
    // A request PHP would reject fails, and is not recorded (PHP refuses it when it's built).
    let invalid = TimeseriesRequest::new("a.test").interval(Interval::Hour);
    assert!(matches!(
        api.stats().timeseries(&invalid).await,
        Err(PlausibleError::TimeseriesInterval { .. })
    ));
    assert_eq!(fake.queries().len(), 5);

    // Events still need a visitor.
    let anonymous = api.events();
    assert!(matches!(
        anonymous.pageview("https://a.test/", Some("a.test")).await,
        Err(PlausibleError::VisitorRequired)
    ));
    fake.assert_nothing_captured();
    let events = api.events().set_visitor("Agent", "1.2.3.4");
    events.pageview("https://a.test/", Some("a.test")).await?;
    events
        .event("Signup", "https://a.test/join")
        .site("a.test")
        .prop("plan", "pro")
        .send()
        .await?;
    events
        .capture_queued(CaptureEventRequest::new("a.test", "https://a.test/q"))
        .await?;
    let batch = events
        .capture_many_queued([
            CaptureEventRequest::new("a.test", "https://a.test/1"),
            CaptureEventRequest::new("b.test", "https://b.test/2"),
        ])
        .await?;
    jobs.assert_batched(|pending| pending.name() == Some("plausible:capture") && pending.jobs().len() == 2);
    let _ = batch;
    fake.assert_event_captured_count(5);
    fake.assert_event_captured(Some(&|event| event.name == "Signup" && event.props["plan"] == "pro"));
    fake.assert_event_not_captured(Some(&|event| event.name == "Refund"));
    fails("Expected nothing to be captured.", || fake.assert_nothing_captured());
    fails("Expected no events to be captured, but some were.", || {
        fake.assert_event_not_captured(None);
    });
    fails("Expected no captured event to match the callback, but one did.", || {
        fake.assert_event_not_captured(Some(&|event| event.name == "Signup"));
    });
    fails("Expected no stats queries, but some were made.", || {
        fake.assert_nothing_queried();
    });
    jobs.assert_not_pushed::<CaptureEventJob>();

    let sites = api.sites();
    let site = sites
        .create(&CreateSiteRequest::new("new.test").timezone("Europe/Bratislava"))
        .await?;
    assert_eq!(site.domain.as_deref(), Some("new.test"));
    assert_eq!(site.timezone.as_deref(), Some("Europe/Bratislava"));
    assert!(sites.delete("old.test").await?);
    sites.update(&UpdateSiteRequest::new("a.test", "b.test")).await?;
    sites.get("a.test").await?;
    assert_eq!(
        sites.list().await?,
        [] as [plausible_for_rust_laravel::data::SiteResult; 0]
    );
    fake.assert_site_created(None);
    fake.assert_site_created(Some("new.test"));
    fake.assert_site_deleted("old.test");
    fake.assert_site_updated("a.test");
    fake.assert_site_not_created(Some("x.test"));
    fake.assert_site_not_deleted(Some("x.test"));
    fake.assert_site_not_updated(Some("x.test"));
    fails("Expected no site to be created, but some were.", || {
        fake.assert_site_not_created(None);
    });
    fails("Expected site [new.test] not to be created, but it was.", || {
        fake.assert_site_not_created(Some("new.test"));
    });
    fails("Expected no site to be deleted, but some were.", || {
        fake.assert_site_not_deleted(None);
    });
    fails("Expected site [old.test] not to be deleted, but it was.", || {
        fake.assert_site_not_deleted(Some("old.test"));
    });
    fails("Expected no site to be updated, but some were.", || {
        fake.assert_site_not_updated(None);
    });
    fails("Expected site [a.test] not to be updated, but it was.", || {
        fake.assert_site_not_updated(Some("a.test"));
    });

    let goals = api.goals();
    goals.create(&CreateGoalRequest::event("a.test", "Signup")).await?;
    assert!(goals.delete("a.test", 7).await?);
    assert!(goals.delete("a.test", "g-1").await?);
    assert_eq!(
        goals.list("a.test").await?,
        [] as [plausible_for_rust_laravel::data::GoalResult; 0]
    );
    fake.assert_goal_created(Some("a.test"));
    fake.assert_goal_deleted("a.test", 7);
    fake.assert_goal_deleted("a.test", GoalId::from("g-1"));
    fake.assert_goal_not_created(Some("b.test"));
    fake.assert_goal_not_deleted(Some("b.test"), None);
    fake.assert_goal_not_deleted(Some("a.test"), Some(GoalId::from(8)));
    fails("Expected no goal to be created, but some were.", || {
        fake.assert_goal_not_created(None);
    });
    fails("Expected no goal to be created for site [a.test], but one was.", || {
        fake.assert_goal_not_created(Some("a.test"));
    });
    fails("Expected no goal to be deleted, but some were.", || {
        fake.assert_goal_not_deleted(None, None);
    });
    fails("Expected no matching goal to be deleted, but one was.", || {
        fake.assert_goal_not_deleted(Some("a.test"), Some(GoalId::from(7)));
    });

    api.shared_links().create("a.test", "Public").await?;
    fake.assert_shared_link_created(Some("a.test"));
    fake.assert_shared_link_not_created(Some("b.test"));
    fails("Expected no shared link to be created, but some were.", || {
        fake.assert_shared_link_not_created(None);
    });
    fails(
        "Expected no shared link to be created for site [a.test], but one was.",
        || {
            fake.assert_shared_link_not_created(Some("a.test"));
        },
    );

    let health = api.health(Some("a.test")).await;
    assert!(health.ok());
    assert_eq!(
        health.message,
        "Plausible is reachable and the API key can read stats for a.test."
    );
    assert_eq!(
        api.health(None).await.message,
        "Plausible is reachable and the API key is accepted by the Sites API."
    );
    assert!(api.ping(None).await);
    assert_eq!(fake.captured().len(), 5);
    let _ = AggregateRequest::new("a.test");
    Ok(())
}
