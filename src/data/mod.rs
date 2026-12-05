//! The crate's input and output structs: the PHP twin's request objects and results.

mod query;
mod requests;
mod results;
mod revenue;

pub use query::{DateRange, Filter, FilterValues, Include, OrderBy};
pub use requests::{
    AggregateRequest, BreakdownRequest, CaptureEventRequest, CreateGoalRequest, CreateSharedLinkRequest,
    CreateSiteRequest, QueryRequest, TimeseriesRequest, UpdateSiteRequest, Visitor,
};
pub use results::{
    AggregateResult, ApiResponse, BreakdownResult, BreakdownRow, GoalId, GoalResult, HealthResult, MetricValue,
    QueryResult, QueryRow, SharedLinkResult, SiteResult, TimeseriesPoint, TimeseriesResult,
};
pub use revenue::Revenue;
