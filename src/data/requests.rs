use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{DateRange, Filter, Include, OrderBy, Revenue};
use crate::PlausibleError;
use crate::enums::{GoalType, Interval, Period};

fn strings(values: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    values.into_iter().map(|value| value.as_ref().to_owned()).collect()
}

fn pair(key: &str, value: impl Into<String>) -> (String, String) {
    (key.to_owned(), value.into())
}

/// The v1 date fields every v1 request shares (`InteractsWithDateRange` in PHP).
#[derive(Debug, Clone, PartialEq, Eq)]
struct V1Range<'a> {
    period: &'a str,
    start: Option<Date>,
    end: Option<Date>,
}

impl V1Range<'_> {
    fn ensure_supported(&self) -> Result<(), PlausibleError> {
        if self.period == Period::All.as_str() {
            return Err(PlausibleError::AllTimeOnV1);
        }
        Ok(())
    }

    // `year` goes to v1 as a custom range from January 1st.
    fn period(&self) -> &str {
        if self.period == Period::Year.as_str() {
            Period::Custom.as_str()
        } else {
            self.period
        }
    }

    fn date(&self) -> Option<String> {
        if self.start.is_none() && self.period != Period::Year.as_str() {
            return None;
        }
        let today = laravel::time::today();
        let Some(start) = self.start else {
            return Some(format!("{},{today}", today.first_of_year()));
        };
        Some(match self.end {
            Some(end) => format!("{start},{end}"),
            None if self.period() == Period::Custom.as_str() => format!("{start},{today}"),
            None => start.to_string(),
        })
    }
}

/// `GET /api/v1/stats/aggregate`: totals of metrics over a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregateRequest {
    /// The site (domain).
    pub site: String,
    /// The metrics (default `visitors`).
    pub metrics: Vec<String>,
    /// v1 filters (`event:page==/blog`), joined with `;`.
    pub filters: Vec<String>,
    /// The period (default `30d`); `all` is v2 only.
    pub period: String,
    /// The start of a custom range, or the anchor date of a period.
    pub start: Option<Date>,
    /// The end of a custom range.
    pub end: Option<Date>,
    /// Compare with the previous period.
    pub compare: bool,
}

impl AggregateRequest {
    /// The visitors of `site` over the last 30 days.
    pub fn new(site: impl Into<String>) -> Self {
        Self {
            site: site.into(),
            metrics: vec!["visitors".to_owned()],
            filters: Vec::new(),
            period: Period::ThirtyDays.as_str().to_owned(),
            start: None,
            end: None,
            compare: false,
        }
    }

    /// The metrics.
    #[must_use]
    pub fn metrics(mut self, metrics: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.metrics = strings(metrics);
        self
    }

    /// The v1 filters.
    #[must_use]
    pub fn filters(mut self, filters: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.filters = strings(filters);
        self
    }

    /// The period.
    #[must_use]
    pub fn period(mut self, period: impl AsRef<str>) -> Self {
        period.as_ref().clone_into(&mut self.period);
        self
    }

    /// The start (or anchor) date.
    #[must_use]
    pub fn start(mut self, start: Date) -> Self {
        self.start = Some(start);
        self
    }

    /// The end date.
    #[must_use]
    pub fn end(mut self, end: Date) -> Self {
        self.end = Some(end);
        self
    }

    /// Compare with the previous period.
    #[must_use]
    pub fn compare(mut self, compare: bool) -> Self {
        self.compare = compare;
        self
    }

    /// The query string pairs, in the PHP twin's order.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::AllTimeOnV1`] for the `all` period.
    pub fn to_query(&self) -> Result<Vec<(String, String)>, PlausibleError> {
        let range = V1Range {
            period: &self.period,
            start: self.start,
            end: self.end,
        };
        range.ensure_supported()?;
        let mut query = vec![
            pair("site_id", self.site.clone()),
            pair("metrics", self.metrics.join(",")),
            pair("period", range.period()),
        ];
        if self.compare {
            query.push(pair("compare", "previous_period"));
        }
        if !self.filters.is_empty() {
            query.push(pair("filters", self.filters.join(";")));
        }
        if let Some(date) = range.date() {
            query.push(pair("date", date));
        }
        Ok(query)
    }
}

/// `GET /api/v1/stats/timeseries`: metrics per day or month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeseriesRequest {
    /// The site (domain).
    pub site: String,
    /// The metrics (default `visitors`).
    pub metrics: Vec<String>,
    /// v1 filters, joined with `;`.
    pub filters: Vec<String>,
    /// `date` (or its alias `day`) or `month`; v1 accepts no other.
    pub interval: String,
    /// The period (default `30d`).
    pub period: String,
    /// The start (or anchor) date.
    pub start: Option<Date>,
    /// The end date.
    pub end: Option<Date>,
}

impl TimeseriesRequest {
    /// The daily visitors of `site` over the last 30 days.
    pub fn new(site: impl Into<String>) -> Self {
        Self {
            site: site.into(),
            metrics: vec!["visitors".to_owned()],
            filters: Vec::new(),
            interval: Interval::Date.as_str().to_owned(),
            period: Period::ThirtyDays.as_str().to_owned(),
            start: None,
            end: None,
        }
    }

    /// The metrics.
    #[must_use]
    pub fn metrics(mut self, metrics: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.metrics = strings(metrics);
        self
    }

    /// The v1 filters.
    #[must_use]
    pub fn filters(mut self, filters: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.filters = strings(filters);
        self
    }

    /// The interval.
    #[must_use]
    pub fn interval(mut self, interval: impl AsRef<str>) -> Self {
        interval.as_ref().clone_into(&mut self.interval);
        self
    }

    /// The period.
    #[must_use]
    pub fn period(mut self, period: impl AsRef<str>) -> Self {
        period.as_ref().clone_into(&mut self.period);
        self
    }

    /// The start (or anchor) date.
    #[must_use]
    pub fn start(mut self, start: Date) -> Self {
        self.start = Some(start);
        self
    }

    /// The end date.
    #[must_use]
    pub fn end(mut self, end: Date) -> Self {
        self.end = Some(end);
        self
    }

    /// The query string pairs, in the PHP twin's order.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::AllTimeOnV1`] for the `all` period, and
    /// [`PlausibleError::TimeseriesInterval`] for an interval other than `date`, `day` or `month`.
    pub fn to_query(&self) -> Result<Vec<(String, String)>, PlausibleError> {
        let range = V1Range {
            period: &self.period,
            start: self.start,
            end: self.end,
        };
        range.ensure_supported()?;
        if !matches!(self.interval.as_str(), "date" | "day" | "month") {
            return Err(PlausibleError::TimeseriesInterval {
                interval: self.interval.clone(),
            });
        }
        let mut query = vec![
            pair("site_id", self.site.clone()),
            pair("metrics", self.metrics.join(",")),
            pair("period", range.period()),
            pair("interval", self.interval.clone()),
        ];
        if !self.filters.is_empty() {
            query.push(pair("filters", self.filters.join(";")));
        }
        if let Some(date) = range.date() {
            query.push(pair("date", date));
        }
        Ok(query)
    }
}

/// `GET /api/v1/stats/breakdown`: metrics per value of a property, one page at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakdownRequest {
    /// The site (domain).
    pub site: String,
    /// The property to break down by (`visit:source`).
    pub property: String,
    /// The metrics (default `visitors`).
    pub metrics: Vec<String>,
    /// v1 filters, joined with `;`.
    pub filters: Vec<String>,
    /// The interval (default `date`).
    pub interval: String,
    /// The period (default `30d`).
    pub period: String,
    /// The start (or anchor) date.
    pub start: Option<Date>,
    /// The end date.
    pub end: Option<Date>,
    /// The page (default 1).
    pub page: i64,
    /// Rows per page, sent as `limit` (default 100).
    pub per_page: i64,
}

impl BreakdownRequest {
    /// The visitors of `site` per `property` value over the last 30 days.
    pub fn new(site: impl Into<String>, property: impl AsRef<str>) -> Self {
        Self {
            site: site.into(),
            property: property.as_ref().to_owned(),
            metrics: vec!["visitors".to_owned()],
            filters: Vec::new(),
            interval: Interval::Date.as_str().to_owned(),
            period: Period::ThirtyDays.as_str().to_owned(),
            start: None,
            end: None,
            page: 1,
            per_page: 100,
        }
    }

    /// The metrics.
    #[must_use]
    pub fn metrics(mut self, metrics: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.metrics = strings(metrics);
        self
    }

    /// The v1 filters.
    #[must_use]
    pub fn filters(mut self, filters: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.filters = strings(filters);
        self
    }

    /// The interval.
    #[must_use]
    pub fn interval(mut self, interval: impl AsRef<str>) -> Self {
        interval.as_ref().clone_into(&mut self.interval);
        self
    }

    /// The period.
    #[must_use]
    pub fn period(mut self, period: impl AsRef<str>) -> Self {
        period.as_ref().clone_into(&mut self.period);
        self
    }

    /// The start (or anchor) date.
    #[must_use]
    pub fn start(mut self, start: Date) -> Self {
        self.start = Some(start);
        self
    }

    /// The end date.
    #[must_use]
    pub fn end(mut self, end: Date) -> Self {
        self.end = Some(end);
        self
    }

    /// The page.
    #[must_use]
    pub fn page(mut self, page: i64) -> Self {
        self.page = page;
        self
    }

    /// Rows per page.
    #[must_use]
    pub fn per_page(mut self, per_page: i64) -> Self {
        self.per_page = per_page;
        self
    }

    /// The query string pairs, in the PHP twin's order.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::AllTimeOnV1`] for the `all` period.
    pub fn to_query(&self) -> Result<Vec<(String, String)>, PlausibleError> {
        let range = V1Range {
            period: &self.period,
            start: self.start,
            end: self.end,
        };
        range.ensure_supported()?;
        let mut query = vec![
            pair("site_id", self.site.clone()),
            pair("metrics", self.metrics.join(",")),
            pair("period", range.period()),
            pair("interval", self.interval.clone()),
            pair("property", self.property.clone()),
            pair("limit", self.per_page.to_string()),
            pair("page", self.page.to_string()),
        ];
        if !self.filters.is_empty() {
            query.push(pair("filters", self.filters.join(";")));
        }
        if let Some(date) = range.date() {
            query.push(pair("date", date));
        }
        Ok(query)
    }
}

/// `POST /api/v2/query`: the Stats API v2.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryRequest {
    /// The site (domain).
    pub site: String,
    /// The metrics.
    pub metrics: Vec<String>,
    /// The date range (default `30d`).
    pub date_range: DateRange,
    /// The dimensions to group by.
    pub dimensions: Vec<String>,
    /// The filters.
    pub filters: Vec<Filter>,
    /// The sort.
    pub order_by: Vec<OrderBy>,
    /// The include options.
    pub include: Include,
    /// `pagination.limit`.
    pub limit: Option<i64>,
    /// `pagination.offset`.
    pub offset: Option<i64>,
}

impl QueryRequest {
    /// `metrics` of `site` over the last 30 days.
    pub fn new(site: impl Into<String>, metrics: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            site: site.into(),
            metrics: strings(metrics),
            date_range: DateRange::Period(Period::ThirtyDays.as_str().to_owned()),
            dimensions: Vec::new(),
            filters: Vec::new(),
            order_by: Vec::new(),
            include: Include::new(),
            limit: None,
            offset: None,
        }
    }

    /// The date range.
    #[must_use]
    pub fn date_range(mut self, range: impl Into<DateRange>) -> Self {
        self.date_range = range.into();
        self
    }

    /// The dimensions.
    #[must_use]
    pub fn dimensions(mut self, dimensions: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.dimensions = strings(dimensions);
        self
    }

    /// The filters.
    #[must_use]
    pub fn filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.filters = filters.into_iter().collect();
        self
    }

    /// The sort.
    #[must_use]
    pub fn order_by(mut self, order_by: impl IntoIterator<Item = OrderBy>) -> Self {
        self.order_by = order_by.into_iter().collect();
        self
    }

    /// The include options.
    #[must_use]
    pub fn include(mut self, include: Include) -> Self {
        self.include = include;
        self
    }

    /// `pagination.limit`.
    #[must_use]
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// `pagination.offset`.
    #[must_use]
    pub fn offset(mut self, offset: i64) -> Self {
        self.offset = Some(offset);
        self
    }

    /// The JSON body, in the PHP twin's key order.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("site_id".to_owned(), Value::String(self.site.clone()));
        body.insert("metrics".to_owned(), self.metrics.clone().into());
        body.insert("date_range".to_owned(), self.date_range.to_json());
        if !self.dimensions.is_empty() {
            body.insert("dimensions".to_owned(), self.dimensions.clone().into());
        }
        if !self.filters.is_empty() {
            body.insert(
                "filters".to_owned(),
                Value::Array(self.filters.iter().map(Filter::to_json).collect()),
            );
        }
        if !self.order_by.is_empty() {
            body.insert(
                "order_by".to_owned(),
                Value::Array(self.order_by.iter().map(OrderBy::to_json).collect()),
            );
        }
        if !self.include.is_empty() {
            body.insert("include".to_owned(), self.include.to_json());
        }
        if self.limit.is_some() || self.offset.is_some() {
            let mut pagination = Map::new();
            if let Some(limit) = self.limit {
                pagination.insert("limit".to_owned(), limit.into());
            }
            if let Some(offset) = self.offset {
                pagination.insert("offset".to_owned(), offset.into());
            }
            body.insert("pagination".to_owned(), Value::Object(pagination));
        }
        Value::Object(body)
    }
}

/// `POST /api/event`: one pageview or custom event, as a visitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureEventRequest {
    /// The site (domain), sent as `domain`.
    pub site: String,
    /// The page URL.
    pub url: String,
    /// The event name (default `pageview`).
    pub name: String,
    /// The referrer.
    pub referrer: Option<String>,
    /// Custom properties.
    pub props: Map<String, Value>,
    /// The revenue of a goal conversion.
    pub revenue: Option<Revenue>,
    /// `false` for a non-interactive event that doesn't affect the bounce rate.
    pub interactive: bool,
}

impl CaptureEventRequest {
    /// A pageview of `url` on `site`.
    pub fn new(site: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            site: site.into(),
            url: url.into(),
            name: "pageview".to_owned(),
            referrer: None,
            props: Map::new(),
            revenue: None,
            interactive: true,
        }
    }

    /// The event name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The referrer.
    #[must_use]
    pub fn referrer(mut self, referrer: impl Into<String>) -> Self {
        self.referrer = Some(referrer.into());
        self
    }

    /// One custom property.
    #[must_use]
    pub fn prop(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(name.into(), value.into());
        self
    }

    /// Custom properties, added to any set before.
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

    /// Whether the event is interactive.
    #[must_use]
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// The JSON body, in the PHP twin's key order.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("domain".to_owned(), Value::String(self.site.clone()));
        body.insert("name".to_owned(), Value::String(self.name.clone()));
        body.insert("url".to_owned(), Value::String(self.url.clone()));
        if let Some(referrer) = &self.referrer {
            body.insert("referrer".to_owned(), Value::String(referrer.clone()));
        }
        if !self.props.is_empty() {
            body.insert("props".to_owned(), Value::Object(self.props.clone()));
        }
        if let Some(revenue) = &self.revenue {
            let mut wire = Map::new();
            wire.insert("currency".to_owned(), Value::String(revenue.currency().to_owned()));
            wire.insert("amount".to_owned(), Value::String(revenue.decimal()));
            body.insert("revenue".to_owned(), Value::Object(wire));
        }
        if !self.interactive {
            body.insert("interactive".to_owned(), Value::Bool(false));
        }
        Value::Object(body)
    }
}

/// `POST /api/v1/sites`: a new site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSiteRequest {
    /// The domain.
    pub domain: String,
    /// The IANA timezone (default `Etc/UTC`).
    pub timezone: String,
}

impl CreateSiteRequest {
    /// A site for `domain`, in `Etc/UTC`.
    pub fn new(domain: impl Into<String>) -> Self {
        Self {
            domain: domain.into(),
            timezone: "Etc/UTC".to_owned(),
        }
    }

    /// The timezone.
    #[must_use]
    pub fn timezone(mut self, timezone: impl Into<String>) -> Self {
        self.timezone = timezone.into();
        self
    }

    /// The JSON body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("domain".to_owned(), Value::String(self.domain.clone()));
        body.insert("timezone".to_owned(), Value::String(self.timezone.clone()));
        Value::Object(body)
    }
}

/// `PUT /api/v1/sites/{site}`: a site's new domain, the only field Plausible changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSiteRequest {
    /// The site to change.
    pub site: String,
    /// Its new domain.
    pub domain: String,
}

impl UpdateSiteRequest {
    /// Move `site` to `domain`.
    pub fn new(site: impl Into<String>, domain: impl Into<String>) -> Self {
        Self {
            site: site.into(),
            domain: domain.into(),
        }
    }

    /// The PHP twin's `UpdateSiteRequest::make($site, $domain, $timezone)`.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::SiteTimezone`] when a timezone is given (the API can't change it), and
    /// [`PlausibleError::EmptySiteUpdate`] without a domain.
    pub fn try_new(
        site: impl Into<String>,
        domain: Option<String>,
        timezone: Option<&str>,
    ) -> Result<Self, PlausibleError> {
        if timezone.is_some() {
            return Err(PlausibleError::SiteTimezone);
        }
        let domain = domain.ok_or(PlausibleError::EmptySiteUpdate)?;
        Ok(Self::new(site, domain))
    }

    /// The JSON body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("domain".to_owned(), Value::String(self.domain.clone()));
        Value::Object(body)
    }
}

/// `PUT /api/v1/sites/goals`: a goal (find-or-create).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateGoalRequest {
    /// The site.
    pub site: String,
    /// `event` or `page`.
    pub goal_type: String,
    /// The event name of an event goal.
    pub event_name: Option<String>,
    /// The page path of a page goal.
    pub page_path: Option<String>,
}

impl CreateGoalRequest {
    /// A goal of `goal_type` on `site`, without its event name or page path.
    pub fn new(site: impl Into<String>, goal_type: impl AsRef<str>) -> Self {
        Self {
            site: site.into(),
            goal_type: goal_type.as_ref().to_owned(),
            event_name: None,
            page_path: None,
        }
    }

    /// A custom-event goal.
    pub fn event(site: impl Into<String>, event_name: impl Into<String>) -> Self {
        Self::new(site, GoalType::Event).event_name(event_name)
    }

    /// A pageview goal.
    pub fn page(site: impl Into<String>, page_path: impl Into<String>) -> Self {
        Self::new(site, GoalType::Page).page_path(page_path)
    }

    /// The event name.
    #[must_use]
    pub fn event_name(mut self, event_name: impl Into<String>) -> Self {
        self.event_name = Some(event_name.into());
        self
    }

    /// The page path.
    #[must_use]
    pub fn page_path(mut self, page_path: impl Into<String>) -> Self {
        self.page_path = Some(page_path.into());
        self
    }

    /// The JSON body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("site_id".to_owned(), Value::String(self.site.clone()));
        body.insert("goal_type".to_owned(), Value::String(self.goal_type.clone()));
        if let Some(event_name) = &self.event_name {
            body.insert("event_name".to_owned(), Value::String(event_name.clone()));
        }
        if let Some(page_path) = &self.page_path {
            body.insert("page_path".to_owned(), Value::String(page_path.clone()));
        }
        Value::Object(body)
    }
}

/// `PUT /api/v1/sites/shared-links`: a shared dashboard link (find-or-create).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSharedLinkRequest {
    /// The site.
    pub site: String,
    /// The link's name.
    pub name: String,
}

impl CreateSharedLinkRequest {
    /// A link named `name` to `site`'s dashboard.
    pub fn new(site: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            site: site.into(),
            name: name.into(),
        }
    }

    /// The JSON body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("site_id".to_owned(), Value::String(self.site.clone()));
        body.insert("name".to_owned(), Value::String(self.name.clone()));
        Value::Object(body)
    }
}

/// The visitor an event is captured as: Plausible counts unique visitors by user agent and IP
/// address, sent as `User-Agent` and `X-Forwarded-For`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visitor {
    /// The user agent.
    pub user_agent: String,
    /// The IP address.
    pub ip_address: String,
}

impl Visitor {
    /// A visitor.
    pub fn new(user_agent: impl Into<String>, ip_address: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
            ip_address: ip_address.into(),
        }
    }

    /// The visitor of an HTTP request: its `User-Agent` header (empty when absent) and client
    /// IP (empty when unknown), as the PHP twin's `fromRequest()` reads them.
    pub fn from_request(request: &laravel::http::Request) -> Self {
        let user_agent = request
            .headers()
            .get(http::header::USER_AGENT)
            .map_or_else(String::new, |value| {
                String::from_utf8_lossy(value.as_bytes()).into_owned()
            });
        // Laravel Rust reports an unknown peer as 0.0.0.0, where PHP's `ip()` is null (sent as '').
        let ip = request.ip();
        let ip_address = if ip.is_unspecified() {
            String::new()
        } else {
            ip.to_string()
        };
        Self::new(user_agent, ip_address)
    }
}
