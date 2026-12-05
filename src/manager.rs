use laravel::queue::BatchId;
use package_toolkit_for_rust_laravel::async_trait;

use crate::actions::{
    CaptureEvent, CheckHealth, CreateGoal, CreateSharedLink, CreateSite, DeleteGoal, DeleteSite, FetchAggregate,
    FetchBreakdown, FetchRealtime, FetchTimeseries, GetSite, ListGoals, ListSites, QueueEvent, QueueEvents,
    RenderScript, RunQuery, UpdateSite,
};
use crate::data::{
    AggregateRequest, ApiResponse, BreakdownRequest, CaptureEventRequest, CreateGoalRequest, CreateSharedLinkRequest,
    CreateSiteRequest, GoalId, GoalResult, HealthResult, QueryRequest, QueryResult, SharedLinkResult, SiteResult,
    TimeseriesRequest, UpdateSiteRequest, Visitor,
};
use crate::{PlausibleApi, PlausibleError};

/// The package's API: thin methods that run an action each.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlausibleManager;

#[async_trait]
impl PlausibleApi for PlausibleManager {
    async fn realtime(&self, site: &str) -> Result<i64, PlausibleError> {
        FetchRealtime.execute(site).await
    }

    async fn aggregate(&self, request: &AggregateRequest) -> Result<ApiResponse, PlausibleError> {
        FetchAggregate.execute(request).await
    }

    async fn timeseries(&self, request: &TimeseriesRequest) -> Result<ApiResponse, PlausibleError> {
        FetchTimeseries.execute(request).await
    }

    async fn breakdown(&self, request: &BreakdownRequest) -> Result<ApiResponse, PlausibleError> {
        FetchBreakdown.execute(request).await
    }

    async fn run_query(&self, request: &QueryRequest) -> Result<QueryResult, PlausibleError> {
        RunQuery.execute(request).await
    }

    async fn capture(
        &self,
        visitor: Option<&Visitor>,
        request: &CaptureEventRequest,
    ) -> Result<ApiResponse, PlausibleError> {
        CaptureEvent.execute(visitor, request).await
    }

    async fn capture_queued(
        &self,
        visitor: Option<&Visitor>,
        request: CaptureEventRequest,
    ) -> Result<(), PlausibleError> {
        QueueEvent.execute(visitor, request).await
    }

    async fn capture_many_queued(
        &self,
        visitor: Option<&Visitor>,
        requests: Vec<CaptureEventRequest>,
    ) -> Result<BatchId, PlausibleError> {
        QueueEvents.execute(visitor, requests).await
    }

    async fn create_site(&self, request: &CreateSiteRequest) -> Result<SiteResult, PlausibleError> {
        CreateSite.execute(request).await
    }

    async fn delete_site(&self, site: &str) -> Result<bool, PlausibleError> {
        DeleteSite.execute(site).await
    }

    async fn get_site(&self, site: &str) -> Result<SiteResult, PlausibleError> {
        GetSite.execute(site).await
    }

    async fn list_sites(&self) -> Result<Vec<SiteResult>, PlausibleError> {
        ListSites.execute().await
    }

    async fn update_site(&self, request: &UpdateSiteRequest) -> Result<SiteResult, PlausibleError> {
        UpdateSite.execute(request).await
    }

    async fn create_goal(&self, request: &CreateGoalRequest) -> Result<GoalResult, PlausibleError> {
        CreateGoal.execute(request).await
    }

    async fn list_goals(&self, site: &str) -> Result<Vec<GoalResult>, PlausibleError> {
        ListGoals.execute(site).await
    }

    async fn delete_goal(&self, site: &str, goal: &GoalId) -> Result<bool, PlausibleError> {
        DeleteGoal.execute(site, goal).await
    }

    async fn create_shared_link(&self, request: &CreateSharedLinkRequest) -> Result<SharedLinkResult, PlausibleError> {
        CreateSharedLink.execute(request).await
    }

    fn script(&self, domain: Option<&str>) -> Result<String, PlausibleError> {
        RenderScript.execute(domain)
    }

    async fn health(&self, site: Option<&str>) -> HealthResult {
        CheckHealth.execute(site).await
    }
}
