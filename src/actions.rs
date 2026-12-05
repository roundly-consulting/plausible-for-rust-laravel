//! The package's use cases. The manager calls them; call them directly when you need one
//! without the container.

mod capture_event;
mod check_health;
mod create_goal;
mod create_shared_link;
mod create_site;
mod delete_goal;
mod delete_site;
mod fetch_aggregate;
mod fetch_breakdown;
mod fetch_realtime;
mod fetch_timeseries;
mod get_site;
mod list_goals;
mod list_sites;
mod queue_event;
mod queue_events;
mod render_script;
mod run_query;
mod update_site;

pub use capture_event::CaptureEvent;
pub use check_health::CheckHealth;
pub use create_goal::CreateGoal;
pub use create_shared_link::CreateSharedLink;
pub use create_site::CreateSite;
pub use delete_goal::DeleteGoal;
pub use delete_site::DeleteSite;
pub use fetch_aggregate::FetchAggregate;
pub use fetch_breakdown::FetchBreakdown;
pub use fetch_realtime::FetchRealtime;
pub use fetch_timeseries::FetchTimeseries;
pub use get_site::GetSite;
pub use list_goals::ListGoals;
pub use list_sites::ListSites;
pub use queue_event::QueueEvent;
pub use queue_events::QueueEvents;
pub use render_script::RenderScript;
pub use run_query::RunQuery;
pub use update_site::UpdateSite;
