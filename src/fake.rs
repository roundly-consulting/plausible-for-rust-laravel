use std::sync::{Mutex, PoisonError};

use laravel::queue::BatchId;
use package_toolkit_for_rust_laravel::async_trait;
use serde_json::json;

use crate::actions::{QueueEvents, RenderScript};
use crate::data::{
    AggregateRequest, ApiResponse, BreakdownRequest, CaptureEventRequest, CreateGoalRequest, CreateSharedLinkRequest,
    CreateSiteRequest, GoalId, GoalResult, HealthResult, QueryRequest, QueryResult, SharedLinkResult, SiteResult,
    TimeseriesRequest, UpdateSiteRequest, Visitor,
};
use crate::{PlausibleApi, PlausibleError};

/// A Stats query the fake recorded.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordedQuery {
    /// `realtime(site)`.
    Realtime(String),
    /// An aggregate.
    Aggregate(AggregateRequest),
    /// A timeseries.
    Timeseries(TimeseriesRequest),
    /// A breakdown.
    Breakdown(BreakdownRequest),
    /// A v2 query.
    Query(QueryRequest),
}

impl RecordedQuery {
    /// `realtime`, `aggregate`, `timeseries`, `breakdown` or `query`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Realtime(_) => "realtime",
            Self::Aggregate(_) => "aggregate",
            Self::Timeseries(_) => "timeseries",
            Self::Breakdown(_) => "breakdown",
            Self::Query(_) => "query",
        }
    }
}

#[derive(Debug, Default)]
struct Recorded {
    events: Vec<CaptureEventRequest>,
    queries: Vec<RecordedQuery>,
    sites_created: Vec<CreateSiteRequest>,
    sites_deleted: Vec<String>,
    sites_updated: Vec<UpdateSiteRequest>,
    goals_created: Vec<CreateGoalRequest>,
    goals_deleted: Vec<(String, String)>,
    shared_links_created: Vec<CreateSharedLinkRequest>,
}

/// An offline, recording stand-in for the API, for host tests: swap it in with
/// `app.swap_as(fake.clone() as Arc<dyn PlausibleApi>)`, so [`plausible()`](crate::plausible),
/// the middleware and [`Trackable`](crate::Trackable) models all reach it.
///
/// Reads answer `{"results": []}` (`200`), site creation answers the requested site, and
/// deletions answer `true`; nothing is sent and nothing is rate limited. A capture still needs
/// a visitor, as in production. `capture_many_queued` records each event and dispatches the
/// batch for real; its jobs send nothing while the fake is bound (assert the batch with
/// `queue::fake()`). The tracking script renders for real.
#[derive(Debug, Default)]
pub struct PlausibleFake {
    recorded: Mutex<Recorded>,
}

fn canned() -> ApiResponse {
    ApiResponse::json_ok(&json!({"results": []}))
}

impl PlausibleFake {
    /// A fake.
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, change: impl FnOnce(&mut Recorded)) {
        change(&mut self.recorded.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn read<T>(&self, read: impl FnOnce(&Recorded) -> T) -> T {
        read(&self.recorded.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The captured events (direct and queued).
    pub fn captured(&self) -> Vec<CaptureEventRequest> {
        self.read(|recorded| recorded.events.clone())
    }

    /// The Stats queries.
    pub fn queries(&self) -> Vec<RecordedQuery> {
        self.read(|recorded| recorded.queries.clone())
    }

    /// Asserts an event was captured (matching `filter`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_event_captured(&self, filter: Option<&dyn Fn(&CaptureEventRequest) -> bool>) {
        let events = self.captured();
        match filter {
            None => assert!(!events.is_empty(), "Expected an event to be captured, but none were."),
            Some(filter) => assert!(
                events.iter().any(filter),
                "Expected a captured event matching the callback, but none did."
            ),
        }
    }

    /// Asserts no event was captured (none matching `filter`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_event_not_captured(&self, filter: Option<&dyn Fn(&CaptureEventRequest) -> bool>) {
        let events = self.captured();
        match filter {
            None => assert!(events.is_empty(), "Expected no events to be captured, but some were."),
            Some(filter) => assert!(
                !events.iter().any(filter),
                "Expected no captured event to match the callback, but one did."
            ),
        }
    }

    /// Asserts nothing was captured.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_captured(&self) {
        assert!(self.captured().is_empty(), "Expected nothing to be captured.");
    }

    /// Asserts exactly `count` events were captured.
    ///
    /// # Panics
    ///
    /// When another number was.
    #[track_caller]
    pub fn assert_event_captured_count(&self, count: usize) {
        assert_eq!(
            self.captured().len(),
            count,
            "Expected [{count}] events to be captured."
        );
    }

    /// Asserts a Stats query was made (matching `filter`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_queried(&self, filter: Option<&dyn Fn(&RecordedQuery) -> bool>) {
        let queries = self.queries();
        match filter {
            None => assert!(!queries.is_empty(), "Expected a stats query, but none were made."),
            Some(filter) => assert!(
                queries.iter().any(filter),
                "Expected a stats query matching the callback, but none did."
            ),
        }
    }

    /// Asserts no Stats query was made.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_queried(&self) {
        assert!(
            self.queries().is_empty(),
            "Expected no stats queries, but some were made."
        );
    }

    /// Asserts a site was created (`domain`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_site_created(&self, domain: Option<&str>) {
        let created = self.read(|recorded| recorded.sites_created.clone());
        match domain {
            None => assert!(!created.is_empty(), "Expected a site to be created, but none were."),
            Some(domain) => assert!(
                created.iter().any(|request| request.domain == domain),
                "Expected site [{domain}] to be created, but it was not."
            ),
        }
    }

    /// Asserts no site was created (not `domain`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_site_not_created(&self, domain: Option<&str>) {
        let created = self.read(|recorded| recorded.sites_created.clone());
        match domain {
            None => assert!(created.is_empty(), "Expected no site to be created, but some were."),
            Some(domain) => assert!(
                !created.iter().any(|request| request.domain == domain),
                "Expected site [{domain}] not to be created, but it was."
            ),
        }
    }

    /// Asserts `domain` was deleted.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_site_deleted(&self, domain: &str) {
        let deleted = self.read(|recorded| recorded.sites_deleted.clone());
        assert!(
            deleted.iter().any(|site| site == domain),
            "Expected site [{domain}] to be deleted, but it was not."
        );
    }

    /// Asserts no site was deleted (not `domain`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_site_not_deleted(&self, domain: Option<&str>) {
        let deleted = self.read(|recorded| recorded.sites_deleted.clone());
        match domain {
            None => assert!(deleted.is_empty(), "Expected no site to be deleted, but some were."),
            Some(domain) => assert!(
                !deleted.iter().any(|site| site == domain),
                "Expected site [{domain}] not to be deleted, but it was."
            ),
        }
    }

    /// Asserts `domain` was updated.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_site_updated(&self, domain: &str) {
        let updated = self.read(|recorded| recorded.sites_updated.clone());
        assert!(
            updated.iter().any(|request| request.site == domain),
            "Expected site [{domain}] to be updated, but it was not."
        );
    }

    /// Asserts no site was updated (not `domain`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_site_not_updated(&self, domain: Option<&str>) {
        let updated = self.read(|recorded| recorded.sites_updated.clone());
        match domain {
            None => assert!(updated.is_empty(), "Expected no site to be updated, but some were."),
            Some(domain) => assert!(
                !updated.iter().any(|request| request.site == domain),
                "Expected site [{domain}] not to be updated, but it was."
            ),
        }
    }

    /// Asserts a goal was created (for `site`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_goal_created(&self, site: Option<&str>) {
        let created = self.read(|recorded| recorded.goals_created.clone());
        match site {
            None => assert!(!created.is_empty(), "Expected a goal to be created, but none were."),
            Some(site) => assert!(
                created.iter().any(|request| request.site == site),
                "Expected a goal to be created for site [{site}], but none was."
            ),
        }
    }

    /// Asserts no goal was created (for `site`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_goal_not_created(&self, site: Option<&str>) {
        let created = self.read(|recorded| recorded.goals_created.clone());
        match site {
            None => assert!(created.is_empty(), "Expected no goal to be created, but some were."),
            Some(site) => assert!(
                !created.iter().any(|request| request.site == site),
                "Expected no goal to be created for site [{site}], but one was."
            ),
        }
    }

    /// Asserts goal `goal` of `site` was deleted.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_goal_deleted(&self, site: &str, goal: impl Into<GoalId>) {
        let goal = goal.into().to_string();
        let deleted = self.read(|recorded| recorded.goals_deleted.clone());
        assert!(
            deleted.iter().any(|(s, id)| s == site && *id == goal),
            "Expected goal [{goal}] on site [{site}] to be deleted, but it was not."
        );
    }

    /// Asserts no goal was deleted (none of `site`, none with id `goal`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_goal_not_deleted(&self, site: Option<&str>, goal: Option<GoalId>) {
        let goal = goal.map(|goal| goal.to_string());
        let deleted = self.read(|recorded| recorded.goals_deleted.clone());
        let matching = deleted
            .iter()
            .any(|(s, id)| site.is_none_or(|site| s == site) && goal.as_deref().is_none_or(|goal| id == goal));
        let message = if site.is_none() && goal.is_none() {
            "Expected no goal to be deleted, but some were."
        } else {
            "Expected no matching goal to be deleted, but one was."
        };
        assert!(!matching, "{message}");
    }

    /// Asserts a shared link was created (for `site`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_shared_link_created(&self, site: Option<&str>) {
        let created = self.read(|recorded| recorded.shared_links_created.clone());
        match site {
            None => assert!(
                !created.is_empty(),
                "Expected a shared link to be created, but none were."
            ),
            Some(site) => assert!(
                created.iter().any(|request| request.site == site),
                "Expected a shared link to be created for site [{site}], but none was."
            ),
        }
    }

    /// Asserts no shared link was created (for `site`, when given).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_shared_link_not_created(&self, site: Option<&str>) {
        let created = self.read(|recorded| recorded.shared_links_created.clone());
        match site {
            None => assert!(
                created.is_empty(),
                "Expected no shared link to be created, but some were."
            ),
            Some(site) => assert!(
                !created.iter().any(|request| request.site == site),
                "Expected no shared link to be created for site [{site}], but one was."
            ),
        }
    }
}

#[async_trait]
impl PlausibleApi for PlausibleFake {
    async fn realtime(&self, site: &str) -> Result<i64, PlausibleError> {
        self.record(|recorded| recorded.queries.push(RecordedQuery::Realtime(site.to_owned())));
        Ok(crate::php::int_cast(&canned().text()))
    }

    async fn aggregate(&self, request: &AggregateRequest) -> Result<ApiResponse, PlausibleError> {
        // PHP refuses the request in its constructor, before the fake sees it.
        request.to_query()?;
        self.record(|recorded| recorded.queries.push(RecordedQuery::Aggregate(request.clone())));
        Ok(canned())
    }

    async fn timeseries(&self, request: &TimeseriesRequest) -> Result<ApiResponse, PlausibleError> {
        // PHP refuses the request in its constructor, before the fake sees it.
        request.to_query()?;
        self.record(|recorded| recorded.queries.push(RecordedQuery::Timeseries(request.clone())));
        Ok(canned())
    }

    async fn breakdown(&self, request: &BreakdownRequest) -> Result<ApiResponse, PlausibleError> {
        // PHP refuses the request in its constructor, before the fake sees it.
        request.to_query()?;
        self.record(|recorded| recorded.queries.push(RecordedQuery::Breakdown(request.clone())));
        Ok(canned())
    }

    async fn run_query(&self, request: &QueryRequest) -> Result<QueryResult, PlausibleError> {
        self.record(|recorded| recorded.queries.push(RecordedQuery::Query(request.clone())));
        Ok(QueryResult::from_response(canned()))
    }

    async fn capture(
        &self,
        visitor: Option<&Visitor>,
        request: &CaptureEventRequest,
    ) -> Result<ApiResponse, PlausibleError> {
        visitor.ok_or(PlausibleError::VisitorRequired)?;
        self.record(|recorded| recorded.events.push(request.clone()));
        Ok(canned())
    }

    async fn capture_queued(
        &self,
        visitor: Option<&Visitor>,
        request: CaptureEventRequest,
    ) -> Result<(), PlausibleError> {
        visitor.ok_or(PlausibleError::VisitorRequired)?;
        self.record(|recorded| recorded.events.push(request));
        Ok(())
    }

    async fn capture_many_queued(
        &self,
        visitor: Option<&Visitor>,
        requests: Vec<CaptureEventRequest>,
    ) -> Result<BatchId, PlausibleError> {
        visitor.ok_or(PlausibleError::VisitorRequired)?;
        self.record(|recorded| recorded.events.extend(requests.iter().cloned()));
        QueueEvents.execute(visitor, requests).await
    }

    async fn create_site(&self, request: &CreateSiteRequest) -> Result<SiteResult, PlausibleError> {
        self.record(|recorded| recorded.sites_created.push(request.clone()));
        Ok(SiteResult::from_json(
            json!({"domain": request.domain, "timezone": request.timezone}),
        ))
    }

    async fn delete_site(&self, site: &str) -> Result<bool, PlausibleError> {
        self.record(|recorded| recorded.sites_deleted.push(site.to_owned()));
        Ok(true)
    }

    async fn get_site(&self, _site: &str) -> Result<SiteResult, PlausibleError> {
        Ok(SiteResult::from_response(&canned()))
    }

    async fn list_sites(&self) -> Result<Vec<SiteResult>, PlausibleError> {
        Ok(Vec::new())
    }

    async fn update_site(&self, request: &UpdateSiteRequest) -> Result<SiteResult, PlausibleError> {
        self.record(|recorded| recorded.sites_updated.push(request.clone()));
        Ok(SiteResult::from_response(&canned()))
    }

    async fn create_goal(&self, request: &CreateGoalRequest) -> Result<GoalResult, PlausibleError> {
        self.record(|recorded| recorded.goals_created.push(request.clone()));
        Ok(GoalResult::from_response(&canned()))
    }

    async fn list_goals(&self, _site: &str) -> Result<Vec<GoalResult>, PlausibleError> {
        Ok(Vec::new())
    }

    async fn delete_goal(&self, site: &str, goal: &GoalId) -> Result<bool, PlausibleError> {
        self.record(|recorded| recorded.goals_deleted.push((site.to_owned(), goal.to_string())));
        Ok(true)
    }

    async fn create_shared_link(&self, request: &CreateSharedLinkRequest) -> Result<SharedLinkResult, PlausibleError> {
        self.record(|recorded| recorded.shared_links_created.push(request.clone()));
        Ok(SharedLinkResult::from_response(&canned()))
    }

    fn is_offline(&self) -> bool {
        true
    }

    fn script(&self, domain: Option<&str>) -> Result<String, PlausibleError> {
        RenderScript.execute(domain)
    }

    async fn health(&self, site: Option<&str>) -> HealthResult {
        let site = site.map(str::to_owned).or_else(crate::handles::default_site);
        HealthResult {
            has_url: true,
            has_key: true,
            reachable: true,
            authorized: true,
            status: Some(200),
            message: match site {
                Some(site) => format!("Plausible is reachable and the API key can read stats for {site}."),
                None => "Plausible is reachable and the API key is accepted by the Sites API.".to_owned(),
            },
        }
    }
}
