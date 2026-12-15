use laravel::queue::BatchId;
use package_toolkit_for_rust_laravel::async_trait;

use crate::PlausibleError;
use crate::data::{
    AggregateRequest, ApiResponse, BreakdownRequest, CaptureEventRequest, CreateGoalRequest, CreateSharedLinkRequest,
    CreateSiteRequest, GoalId, GoalResult, HealthResult, QueryRequest, QueryResult, SharedLinkResult, SiteResult,
    TimeseriesRequest, UpdateSiteRequest, Visitor,
};

/// Everything the package offers an application: the Stats, Events and Sites APIs, the
/// tracking script and the health check. [`plausible()`](crate::plausible) resolves it; the
/// handles on `dyn PlausibleApi` ([`stats()`](crate::Stats), [`events()`](crate::Events), …)
/// call these methods, so a [`PlausibleFake`](crate::PlausibleFake) sees every call.
#[async_trait]
pub trait PlausibleApi: Send + Sync {
    /// The visitors on `site` in the last five minutes.
    async fn realtime(&self, site: &str) -> Result<i64, PlausibleError>;

    /// `GET /api/v1/stats/aggregate`.
    async fn aggregate(&self, request: &AggregateRequest) -> Result<ApiResponse, PlausibleError>;

    /// `GET /api/v1/stats/timeseries`.
    async fn timeseries(&self, request: &TimeseriesRequest) -> Result<ApiResponse, PlausibleError>;

    /// `GET /api/v1/stats/breakdown`.
    async fn breakdown(&self, request: &BreakdownRequest) -> Result<ApiResponse, PlausibleError>;

    /// `POST /api/v2/query`.
    async fn run_query(&self, request: &QueryRequest) -> Result<QueryResult, PlausibleError>;

    /// `POST /api/event`, as `visitor` (required).
    async fn capture(
        &self,
        visitor: Option<&Visitor>,
        request: &CaptureEventRequest,
    ) -> Result<ApiResponse, PlausibleError>;

    /// Queues one capture, as `visitor` (required).
    async fn capture_queued(
        &self,
        visitor: Option<&Visitor>,
        request: CaptureEventRequest,
    ) -> Result<(), PlausibleError>;

    /// Queues many captures as one batch named `plausible:capture`, as `visitor` (required).
    async fn capture_many_queued(
        &self,
        visitor: Option<&Visitor>,
        requests: Vec<CaptureEventRequest>,
    ) -> Result<BatchId, PlausibleError>;

    /// `POST /api/v1/sites`.
    async fn create_site(&self, request: &CreateSiteRequest) -> Result<SiteResult, PlausibleError>;

    /// `DELETE /api/v1/sites/{site}`.
    async fn delete_site(&self, site: &str) -> Result<bool, PlausibleError>;

    /// `GET /api/v1/sites/{site}`.
    async fn get_site(&self, site: &str) -> Result<SiteResult, PlausibleError>;

    /// `GET /api/v1/sites`, every page.
    async fn list_sites(&self) -> Result<Vec<SiteResult>, PlausibleError>;

    /// `PUT /api/v1/sites/{site}`.
    async fn update_site(&self, request: &UpdateSiteRequest) -> Result<SiteResult, PlausibleError>;

    /// `PUT /api/v1/sites/goals`.
    async fn create_goal(&self, request: &CreateGoalRequest) -> Result<GoalResult, PlausibleError>;

    /// `GET /api/v1/sites/goals`, every page.
    async fn list_goals(&self, site: &str) -> Result<Vec<GoalResult>, PlausibleError>;

    /// `DELETE /api/v1/sites/goals/{goal}`.
    async fn delete_goal(&self, site: &str, goal: &GoalId) -> Result<bool, PlausibleError>;

    /// `PUT /api/v1/sites/shared-links`.
    async fn create_shared_link(&self, request: &CreateSharedLinkRequest) -> Result<SharedLinkResult, PlausibleError>;

    /// The tracking-script tag for `domain` (default `PLAUSIBLE_SCRIPT_DOMAIN`, then
    /// `PLAUSIBLE_SITE`); empty without one.
    ///
    /// # Errors
    ///
    /// When the view can't be rendered.
    fn script(&self, domain: Option<&str>) -> Result<String, PlausibleError>;

    /// The configuration and the API key, checked without raising.
    async fn health(&self, site: Option<&str>) -> HealthResult;

    /// Whether this API is offline (the fake), so a [`CaptureEventJob`](crate::CaptureEventJob)
    /// that runs while it is bound sends nothing: the PHP fake fakes the HTTP client for the
    /// Plausible URL, so its batch jobs stay offline too.
    #[doc(hidden)]
    fn is_offline(&self) -> bool {
        false
    }
}
