//! How the package's errors behave inside the application.

mod common;

use std::sync::{Arc, Mutex};

use plausible_for_rust_laravel::PlausibleError;

/// A server-side failure (no URL, a broken Plausible) is reported like any other 5xx, as the
/// PHP twin leaves its exceptions reportable.
#[laravel::test]
async fn a_server_error_is_reported() -> laravel::Result<()> {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&seen);
    let app = common::configure()
        .with_errors(move |errors, _| {
            let sink = Arc::clone(&sink);
            errors.report_all(move |error| sink.lock().unwrap().push(error.to_string()));
        })
        .create();
    app.scope(async || {
        laravel::report(PlausibleError::MissingUrl);
        laravel::report(PlausibleError::RequestFailed {
            status: 500,
            summary: None,
        });
        Ok::<(), laravel::Error>(())
    })
    .await?;
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[0].contains("Missing Plausible URL"), "{seen:?}");
    assert!(seen[1].contains("status code 500"), "{seen:?}");
    Ok(())
}
