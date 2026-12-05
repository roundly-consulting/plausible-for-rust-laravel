//! Plausible Analytics for Laravel Rust: the Stats API (v1 and v2, with a fluent, cacheable
//! query builder), the Events API (server-side pageviews and custom events, queued or not,
//! with revenue), the Sites API (sites, goals, shared links), the tracking-script tag, a
//! health check, client-side rate limits, and a recording fake.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`plausible()`]: the facade stand-in, resolving the [`PlausibleApi`] contract from the
//!   container (a test can swap in [`PlausibleFake`]); its handles are
//!   [`stats()`](Stats), [`events()`](Events),
//!   [`sites()`](Sites), [`goals()`](Goals) and
//!   [`shared_links()`](SharedLinks);
//! - [`PlausibleManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register [`PlausibleServiceProvider`] in your application:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(plausible_for_rust_laravel::PlausibleServiceProvider);
//! });
//! ```

use laravel::container::Inject;

pub mod actions;
mod commands;
mod config;
mod contract;
pub mod data;
pub mod enums;
mod error;
mod fake;
mod handles;
mod jobs;
mod manager;
mod middleware;
mod php;
mod provider;
mod query;
mod trackable;
mod transport;

pub use commands::health;
pub use config::{Blankable, Flag, PlausibleConfig};
pub use contract::PlausibleApi;
/// Re-exported for the enums' `label()` and `options()`, so hosts need no enums line.
pub use enums_for_rust_laravel::Helpers;
pub use error::PlausibleError;
pub use fake::{PlausibleFake, RecordedQuery};
pub use handles::{Events, Goals, PendingEvent, SharedLinks, Sites, Stats, default_site};
pub use jobs::CaptureEventJob;
pub use manager::PlausibleManager;
pub use middleware::{remember_visitor, track_pageview, track_pageview_for};
pub use provider::PlausibleServiceProvider;
pub use query::PendingStatsQuery;
pub use trackable::{TrackHook, Trackable, dispatch_plausible_event, track};
pub use transport::MAX_BODY_BYTES;

/// The view namespace: `plausible::components.script`.
pub const NAMESPACE: &str = "plausible";

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
/// application, or the container's error when the provider isn't registered.
pub async fn plausible() -> laravel::Result<Inject<dyn PlausibleApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn PlausibleApi>().await
}
