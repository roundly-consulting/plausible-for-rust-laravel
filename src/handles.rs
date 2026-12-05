//! The sub-areas of the API (`plausible.stats()`, `.events()`, `.sites()`, `.goals()`,
//! `.shared_links()`), the PHP twin's repositories. Each one calls the [`PlausibleApi`]
//! contract, so a fake sees every call.

use laravel::queue::BatchId;
use serde_json::Value;

use crate::config::PlausibleConfig;
use crate::data::{
    AggregateRequest, AggregateResult, ApiResponse, BreakdownRequest, BreakdownResult, CaptureEventRequest,
    CreateGoalRequest, CreateSharedLinkRequest, CreateSiteRequest, GoalId, GoalResult, QueryRequest, QueryResult,
    Revenue, SharedLinkResult, SiteResult, TimeseriesRequest, TimeseriesResult, UpdateSiteRequest, Visitor,
};
use crate::query::PendingStatsQuery;
use crate::{PlausibleApi, PlausibleError};

impl dyn PlausibleApi {
    /// The Stats API.
    pub fn stats(&self) -> Stats<'_> {
        Stats { api: self }
    }

    /// The Events API. Set the visitor ([`Events::set_visitor`] or [`Events::from_request`])
    /// before capturing.
    pub fn events(&self) -> Events<'_> {
        Events {
            api: self,
            visitor: None,
        }
    }

    /// The Sites API: sites.
    pub fn sites(&self) -> Sites<'_> {
        Sites { api: self }
    }

    /// The Sites API: goals.
    pub fn goals(&self) -> Goals<'_> {
        Goals { api: self }
    }

    /// The Sites API: shared dashboard links.
    pub fn shared_links(&self) -> SharedLinks<'_> {
        SharedLinks { api: self }
    }

    /// Whether Plausible is reachable and accepts the API key ([`PlausibleApi::health`]).
    pub async fn ping(&self, site: Option<&str>) -> bool {
        self.health(site).await.ok()
    }
}

/// The default site (`PLAUSIBLE_SITE`), when set.
pub fn default_site() -> Option<String> {
    PlausibleConfig::current().site().map(str::to_owned)
}

/// The Stats API.
#[derive(Clone, Copy)]
pub struct Stats<'a> {
    api: &'a dyn PlausibleApi,
}

impl<'a> Stats<'a> {
    /// A fluent query of `site`.
    pub fn for_site(&self, site: impl Into<String>) -> PendingStatsQuery<'a> {
        PendingStatsQuery::new(self.api, Some(site.into()))
    }

    /// A fluent query of the default site.
    pub fn query(&self) -> PendingStatsQuery<'a> {
        PendingStatsQuery::new(self.api, default_site())
    }

    /// The visitors on `site` in the last five minutes.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn realtime(&self, site: &str) -> Result<i64, PlausibleError> {
        self.api.realtime(site).await
    }

    /// The raw aggregate response.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn aggregate(&self, request: &AggregateRequest) -> Result<ApiResponse, PlausibleError> {
        self.api.aggregate(request).await
    }

    /// The typed aggregate.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn aggregate_result(&self, request: &AggregateRequest) -> Result<AggregateResult, PlausibleError> {
        Ok(AggregateResult::from_response(self.api.aggregate(request).await?))
    }

    /// The raw timeseries response.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn timeseries(&self, request: &TimeseriesRequest) -> Result<ApiResponse, PlausibleError> {
        self.api.timeseries(request).await
    }

    /// The typed timeseries.
    ///
    /// # Errors
    ///
    /// Every Stats API failure, and an unreadable date.
    pub async fn timeseries_result(&self, request: &TimeseriesRequest) -> Result<TimeseriesResult, PlausibleError> {
        TimeseriesResult::from_response(self.api.timeseries(request).await?)
    }

    /// The raw breakdown response.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn breakdown(&self, request: &BreakdownRequest) -> Result<ApiResponse, PlausibleError> {
        self.api.breakdown(request).await
    }

    /// The typed breakdown.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn breakdown_result(&self, request: &BreakdownRequest) -> Result<BreakdownResult, PlausibleError> {
        Ok(BreakdownResult::from_response(self.api.breakdown(request).await?))
    }

    /// A Stats API v2 query.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn run_query(&self, request: &QueryRequest) -> Result<QueryResult, PlausibleError> {
        self.api.run_query(request).await
    }
}

/// The Events API, as one visitor.
#[derive(Clone)]
pub struct Events<'a> {
    api: &'a dyn PlausibleApi,
    visitor: Option<Visitor>,
}

impl<'a> Events<'a> {
    /// Captures as this visitor.
    #[must_use]
    pub fn set_visitor(mut self, user_agent: impl Into<String>, ip_address: impl Into<String>) -> Self {
        self.visitor = Some(Visitor::new(user_agent, ip_address));
        self
    }

    /// Captures as the visitor of `request`: its user agent (empty when absent) and client IP.
    #[must_use]
    pub fn from_request(mut self, request: &laravel::http::Request) -> Self {
        self.visitor = Some(Visitor::from_request(request));
        self
    }

    /// Captures as `visitor`.
    #[must_use]
    pub fn visitor(mut self, visitor: Visitor) -> Self {
        self.visitor = Some(visitor);
        self
    }

    /// Captures one event.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and every Events API failure.
    pub async fn capture(&self, request: &CaptureEventRequest) -> Result<ApiResponse, PlausibleError> {
        self.api.capture(self.visitor.as_ref(), request).await
    }

    /// Captures a pageview of `url` on `site` (default: `PLAUSIBLE_SITE`).
    ///
    /// # Errors
    ///
    /// [`PlausibleError::MissingSite`] without a site, and as [`capture`](Self::capture).
    pub async fn pageview(&self, url: &str, site: Option<&str>) -> Result<ApiResponse, PlausibleError> {
        let site = resolve_site(site)?;
        self.capture(&CaptureEventRequest::new(site, url)).await
    }

    /// A custom event (a goal such as `Signup`) on `url`: add props, revenue or a site, then
    /// [`send`](PendingEvent::send) it.
    pub fn event(&self, name: impl Into<String>, url: impl Into<String>) -> PendingEvent<'_, 'a> {
        PendingEvent {
            events: self,
            name: name.into(),
            url: url.into(),
            site: None,
            referrer: None,
            props: serde_json::Map::new(),
            revenue: None,
            interactive: true,
        }
    }

    /// Captures many events one after another; the first failure stops.
    ///
    /// # Errors
    ///
    /// As [`capture`](Self::capture).
    pub async fn capture_many(
        &self,
        requests: impl IntoIterator<Item = CaptureEventRequest>,
    ) -> Result<Vec<ApiResponse>, PlausibleError> {
        let mut responses = Vec::new();
        for request in requests {
            responses.push(self.capture(&request).await?);
        }
        Ok(responses)
    }

    /// Queues one capture, so it never blocks the response.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and a queue failure.
    pub async fn capture_queued(&self, request: CaptureEventRequest) -> Result<(), PlausibleError> {
        self.api.capture_queued(self.visitor.as_ref(), request).await
    }

    /// Queues many captures as one batch (`plausible:capture`).
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and a queue failure.
    pub async fn capture_many_queued(
        &self,
        requests: impl IntoIterator<Item = CaptureEventRequest>,
    ) -> Result<BatchId, PlausibleError> {
        self.api
            .capture_many_queued(self.visitor.as_ref(), requests.into_iter().collect())
            .await
    }
}

fn resolve_site(site: Option<&str>) -> Result<String, PlausibleError> {
    site.map(str::to_owned)
        .or_else(default_site)
        .ok_or(PlausibleError::MissingSite)
}

/// A custom event being built ([`Events::event`]).
pub struct PendingEvent<'e, 'a> {
    events: &'e Events<'a>,
    name: String,
    url: String,
    site: Option<String>,
    referrer: Option<String>,
    props: serde_json::Map<String, Value>,
    revenue: Option<Revenue>,
    interactive: bool,
}

impl PendingEvent<'_, '_> {
    /// One custom property.
    #[must_use]
    pub fn prop(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(name.into(), value.into());
        self
    }

    /// Custom properties.
    #[must_use]
    pub fn props<K: Into<String>, V: Into<Value>>(mut self, props: impl IntoIterator<Item = (K, V)>) -> Self {
        for (name, value) in props {
            self.props.insert(name.into(), value.into());
        }
        self
    }

    /// The revenue.
    #[must_use]
    pub fn revenue(mut self, revenue: Revenue) -> Self {
        self.revenue = Some(revenue);
        self
    }

    /// The site (default: `PLAUSIBLE_SITE`).
    #[must_use]
    pub fn site(mut self, site: impl Into<String>) -> Self {
        self.site = Some(site.into());
        self
    }

    /// The referrer.
    #[must_use]
    pub fn referrer(mut self, referrer: impl Into<String>) -> Self {
        self.referrer = Some(referrer.into());
        self
    }

    /// Whether the event is interactive (default `true`).
    #[must_use]
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Captures the event.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::MissingSite`] without a site, and as [`Events::capture`].
    pub async fn send(self) -> Result<ApiResponse, PlausibleError> {
        let site = resolve_site(self.site.as_deref())?;
        let mut request = CaptureEventRequest::new(site, self.url)
            .name(self.name)
            .interactive(self.interactive);
        request.referrer = self.referrer;
        request.props = self.props;
        request.revenue = self.revenue;
        self.events.capture(&request).await
    }
}

/// The Sites API: sites.
#[derive(Clone, Copy)]
pub struct Sites<'a> {
    api: &'a dyn PlausibleApi,
}

impl Sites<'_> {
    /// Creates a site.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn create(&self, request: &CreateSiteRequest) -> Result<SiteResult, PlausibleError> {
        self.api.create_site(request).await
    }

    /// Deletes a site and all its stats; `false` when Plausible says it didn't.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn delete(&self, site: &str) -> Result<bool, PlausibleError> {
        self.api.delete_site(site).await
    }

    /// One site.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn get(&self, site: &str) -> Result<SiteResult, PlausibleError> {
        self.api.get_site(site).await
    }

    /// Every site, all pages.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn list(&self) -> Result<Vec<SiteResult>, PlausibleError> {
        self.api.list_sites().await
    }

    /// Moves a site to a new domain.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn update(&self, request: &UpdateSiteRequest) -> Result<SiteResult, PlausibleError> {
        self.api.update_site(request).await
    }
}

/// The Sites API: goals.
#[derive(Clone, Copy)]
pub struct Goals<'a> {
    api: &'a dyn PlausibleApi,
}

impl Goals<'_> {
    /// Finds or creates a goal.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn create(&self, request: &CreateGoalRequest) -> Result<GoalResult, PlausibleError> {
        self.api.create_goal(request).await
    }

    /// Every goal of `site`, all pages.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn list(&self, site: &str) -> Result<Vec<GoalResult>, PlausibleError> {
        self.api.list_goals(site).await
    }

    /// Deletes a goal of `site`; `false` when Plausible says it didn't.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn delete(&self, site: &str, goal: impl Into<GoalId>) -> Result<bool, PlausibleError> {
        self.api.delete_goal(site, &goal.into()).await
    }
}

/// The Sites API: shared dashboard links.
#[derive(Clone, Copy)]
pub struct SharedLinks<'a> {
    api: &'a dyn PlausibleApi,
}

impl SharedLinks<'_> {
    /// Finds or creates the link `name` to `site`'s dashboard.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn create(&self, site: &str, name: &str) -> Result<SharedLinkResult, PlausibleError> {
        self.create_from(&CreateSharedLinkRequest::new(site, name)).await
    }

    /// Finds or creates a link.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn create_from(&self, request: &CreateSharedLinkRequest) -> Result<SharedLinkResult, PlausibleError> {
        self.api.create_shared_link(request).await
    }
}
