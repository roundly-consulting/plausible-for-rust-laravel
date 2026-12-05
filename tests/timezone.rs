//! "Today" is the application's day (`APP_TIMEZONE`, the PHP `app.timezone`), not UTC's.

mod common;

use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use plausible_for_rust_laravel::plausible;
use serde_json::json;

fn create_in_kiritimati() -> Application {
    common::configure()
        .with_envs([
            ("PLAUSIBLE_SITE", "example.com"),
            ("APP_TIMEZONE", "Pacific/Kiritimati"),
        ])
        .create()
}

#[laravel::test(app = create_in_kiritimati)]
async fn date_ranges_end_on_the_application_zones_today(app: Application) -> laravel::Result<()> {
    // 11:00 UTC on 31 December is already 1 January, 01:00, in Kiritimati (UTC+14).
    let now: Timestamp = "2025-12-31T11:00:00Z".parse().unwrap_or_else(|error| panic!("{error}"));
    app.travel_to(now);
    let http = client::fake().with("*", client::response().json(json!({"results": {}})));
    let api = plausible().await?;
    let stats = api.stats();

    stats.query().yesterday().aggregate().await?;
    stats.query().since(date(2025, 12, 1)).aggregate().await?;
    stats.query().this_year().aggregate().await?;

    let urls: Vec<String> = http.sent().iter().map(|request| request.url().to_owned()).collect();
    assert!(urls[0].contains("date=2025-12-31%2C2025-12-31"), "{}", urls[0]);
    assert!(urls[1].contains("date=2025-12-01%2C2026-01-01"), "{}", urls[1]);
    assert!(urls[2].contains("date=2026-01-01%2C2026-01-01"), "{}", urls[2]);
    Ok(())
}

#[test]
fn an_unknown_zone_stops_the_boot() {
    let booted = std::panic::catch_unwind(|| {
        let app = common::configure()
            .with_envs([("APP_TIMEZONE", "Mars/Olympus")])
            .create();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        runtime.map(|runtime| runtime.block_on(app.boot()))
    });
    assert!(!matches!(booted, Ok(Ok(Ok(())))));
}
