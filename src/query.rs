//! The fluent Stats builder (the PHP twin's `PendingStatsQuery`).

use std::ops::ControlFlow;
use std::sync::Mutex;
use std::time::Duration;

use futures_util::Stream;
use laravel::time::civil::Date;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::data::{
    AggregateRequest, AggregateResult, ApiResponse, BreakdownRequest, BreakdownResult, BreakdownRow, DateRange, Filter,
    FilterValues, Include, OrderBy, QueryRequest, QueryResult, TimeseriesRequest, TimeseriesResult,
};
use crate::enums::Period;
use crate::{PlausibleApi, PlausibleError, php};

const DEFAULT_PER_PAGE: i64 = 100;

/// Accumulates a Stats query and runs it on a terminal call: [`aggregate`](Self::aggregate),
/// [`timeseries`](Self::timeseries), [`breakdown`](Self::breakdown), [`cursor`](Self::cursor),
/// [`each`](Self::each), [`realtime`](Self::realtime) or [`run`](Self::run) (the Stats API
/// v2). Build one with `plausible.stats().for_site("example.com")`.
#[derive(Clone)]
pub struct PendingStatsQuery<'a> {
    api: &'a dyn PlausibleApi,
    site: Option<String>,
    metrics: Vec<String>,
    filters: Vec<String>,
    array_filters: Vec<Filter>,
    dimensions: Vec<String>,
    order_by: Vec<OrderBy>,
    include: Include,
    period: Option<String>,
    interval: Option<String>,
    start: Option<Date>,
    end: Option<Date>,
    compare: bool,
    property: Option<String>,
    page: i64,
    per_page: Option<i64>,
    cache: Option<(Duration, Option<String>)>,
}

impl<'a> PendingStatsQuery<'a> {
    pub(crate) fn new(api: &'a dyn PlausibleApi, site: Option<String>) -> Self {
        Self {
            api,
            site,
            metrics: Vec::new(),
            filters: Vec::new(),
            array_filters: Vec::new(),
            dimensions: Vec::new(),
            order_by: Vec::new(),
            include: Include::new(),
            period: None,
            interval: None,
            start: None,
            end: None,
            compare: false,
            property: None,
            page: 1,
            per_page: None,
            cache: None,
        }
    }

    /// The site.
    #[must_use]
    pub fn for_site(mut self, site: impl Into<String>) -> Self {
        self.site = Some(site.into());
        self
    }

    /// The metrics (default `visitors`).
    #[must_use]
    pub fn metrics(mut self, metrics: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.metrics = metrics.into_iter().map(|metric| metric.as_ref().to_owned()).collect();
        self
    }

    /// A v1 filter (`event:page==/blog`), for `aggregate`, `timeseries` and `breakdown`.
    #[must_use]
    pub fn filter(mut self, filter: impl Into<String>) -> Self {
        self.filters.push(filter.into());
        self
    }

    /// A v2 filter, for `run`.
    #[must_use]
    pub fn filter_v2(mut self, filter: impl Into<Filter>) -> Self {
        self.array_filters.push(filter.into());
        self
    }

    /// A v2 filter, `[operator, field, values]`; several are combined with `and`.
    #[must_use]
    pub fn where_(mut self, field: impl AsRef<str>, operator: impl AsRef<str>, values: impl FilterValues) -> Self {
        self.array_filters.push(Filter::condition(operator, field, values));
        self
    }

    /// A v2 filter joined to the previous one under `or`.
    #[must_use]
    pub fn or_where(mut self, field: impl AsRef<str>, operator: impl AsRef<str>, values: impl FilterValues) -> Self {
        let filter = Filter::condition(operator, field, values);
        let joined = match self.array_filters.pop() {
            None => filter,
            Some(last) => last.or_with(filter),
        };
        self.array_filters.push(joined);
        self
    }

    /// The period. Any period but `custom` drops an earlier date range.
    #[must_use]
    pub fn period(mut self, period: impl AsRef<str>) -> Self {
        let period = period.as_ref().to_owned();
        if period != Period::Custom.as_str() {
            self.start = None;
            self.end = None;
        }
        self.period = Some(period);
        self
    }

    /// Today.
    #[must_use]
    pub fn today(self) -> Self {
        self.period(Period::Day)
    }

    /// Yesterday.
    #[must_use]
    pub fn yesterday(self) -> Self {
        let yesterday = crate::config::today()
            .yesterday()
            .unwrap_or_else(|_| crate::config::today());
        self.between(yesterday, yesterday)
    }

    /// The last 7 days.
    #[must_use]
    pub fn last_7_days(self) -> Self {
        self.period(Period::SevenDays)
    }

    /// The last 30 days.
    #[must_use]
    pub fn last_30_days(self) -> Self {
        self.period(Period::ThirtyDays)
    }

    /// The last 6 months.
    #[must_use]
    pub fn last_6_months(self) -> Self {
        self.period(Period::SixMonths)
    }

    /// The last 12 months.
    #[must_use]
    pub fn last_12_months(self) -> Self {
        self.period(Period::TwelveMonths)
    }

    /// This month.
    #[must_use]
    pub fn this_month(self) -> Self {
        self.period(Period::Month)
    }

    /// The previous calendar month.
    #[must_use]
    pub fn last_month(self) -> Self {
        let first = crate::config::today().first_of_month();
        let start = first.checked_sub(laravel::time::Span::new().months(1)).unwrap_or(first);
        self.between(start, start.last_of_month())
    }

    /// This year (sent to v1 as a custom range from January 1st).
    #[must_use]
    pub fn this_year(self) -> Self {
        self.period(Period::Year)
    }

    /// All time (the Stats API v2 only).
    #[must_use]
    pub fn all_time(self) -> Self {
        self.period(Period::All)
    }

    /// The interval (default `date`).
    #[must_use]
    pub fn interval(mut self, interval: impl AsRef<str>) -> Self {
        self.interval = Some(interval.as_ref().to_owned());
        self
    }

    /// A custom range, both days included.
    #[must_use]
    pub fn between(mut self, start: Date, end: Date) -> Self {
        self.start = Some(start);
        self.end = Some(end);
        self.period = Some(Period::Custom.as_str().to_owned());
        self
    }

    /// A custom range from `start` through today.
    #[must_use]
    pub fn since(self, start: Date) -> Self {
        self.between(start, crate::config::today())
    }

    /// Compare with the previous period (v1 aggregate).
    #[must_use]
    pub fn compare(mut self, compare: bool) -> Self {
        self.compare = compare;
        self
    }

    /// The breakdown property.
    #[must_use]
    pub fn property(mut self, property: impl AsRef<str>) -> Self {
        self.property = Some(property.as_ref().to_owned());
        self
    }

    /// The page (from 1).
    #[must_use]
    pub fn page(mut self, page: i64) -> Self {
        self.page = page;
        self
    }

    /// Rows per page (default 100).
    #[must_use]
    pub fn per_page(mut self, per_page: i64) -> Self {
        self.per_page = Some(per_page);
        self
    }

    /// The v2 dimensions.
    #[must_use]
    pub fn dimensions(mut self, dimensions: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.dimensions = dimensions
            .into_iter()
            .map(|dimension| dimension.as_ref().to_owned())
            .collect();
        self
    }

    /// The v2 sort.
    #[must_use]
    pub fn order_by(mut self, order_by: impl IntoIterator<Item = OrderBy>) -> Self {
        self.order_by = order_by.into_iter().collect();
        self
    }

    /// The v2 include options.
    #[must_use]
    pub fn include(mut self, include: Include) -> Self {
        self.include = include;
        self
    }

    /// Caches the terminal call for `ttl` in `store` (default: the default store), keyed by the
    /// query (`plausible:stats:{md5}`, the PHP twin's key).
    #[must_use]
    pub fn cache(mut self, ttl: Duration, store: Option<&str>) -> Self {
        self.cache = Some((ttl, store.map(str::to_owned)));
        self
    }

    /// The metric totals.
    ///
    /// # Errors
    ///
    /// No site, the `all` period, and every Stats API failure.
    pub async fn aggregate(&self) -> Result<AggregateResult, PlausibleError> {
        let request = self.aggregate_request()?;
        let response = self
            .cached_response("aggregate", || self.api.aggregate(&request))
            .await?;
        Ok(AggregateResult::from_response(response))
    }

    /// The metrics per day or month.
    ///
    /// # Errors
    ///
    /// No site, the `all` period, an interval v1 refuses, and every Stats API failure.
    pub async fn timeseries(&self) -> Result<TimeseriesResult, PlausibleError> {
        let request = self.timeseries_request()?;
        let response = self
            .cached_response("timeseries", || self.api.timeseries(&request))
            .await?;
        TimeseriesResult::from_response(response)
    }

    /// One page of the breakdown by the [`property`](Self::property).
    ///
    /// # Errors
    ///
    /// [`PlausibleError::MissingProperty`] without a property, and as
    /// [`aggregate`](Self::aggregate).
    pub async fn breakdown(&self) -> Result<BreakdownResult, PlausibleError> {
        let property = self.property.clone().ok_or(PlausibleError::MissingProperty)?;
        let request = self.breakdown_request(&property)?;
        let response = self
            .cached_response("breakdown", || self.api.breakdown(&request))
            .await?;
        Ok(BreakdownResult::from_response(response))
    }

    /// Every breakdown row, from page 1, fetched a page at a time. The walk ends on an empty
    /// page or one shorter than the page size.
    ///
    /// # Errors
    ///
    /// Each item is a row, or the error that ended the walk ([`PlausibleError::MissingProperty`]
    /// without a property).
    pub fn cursor(&self) -> impl Stream<Item = Result<BreakdownRow, PlausibleError>> + '_ {
        let per_page = self.resolve_per_page();
        futures_util::stream::unfold(
            (Some(1_i64), Vec::<BreakdownRow>::new().into_iter()),
            move |(mut page, mut rows)| async move {
                loop {
                    if let Some(row) = rows.next() {
                        return Some((Ok(row), (page, rows)));
                    }
                    let current = page?;
                    let query = self.clone().page(current);
                    match query.breakdown().await {
                        Ok(result) => {
                            let fetched = result.rows;
                            let full =
                                !fetched.is_empty() && i64::try_from(fetched.len()).unwrap_or(i64::MAX) >= per_page;
                            page = full.then_some(current + 1);
                            rows = fetched.into_iter();
                        }
                        Err(error) => return Some((Err(error), (None, Vec::new().into_iter()))),
                    }
                }
            },
        )
    }

    /// Calls `callback` with every breakdown row; [`ControlFlow::Break`] stops the walk.
    ///
    /// # Errors
    ///
    /// As [`cursor`](Self::cursor).
    pub async fn each(&self, mut callback: impl FnMut(BreakdownRow) -> ControlFlow<()>) -> Result<(), PlausibleError> {
        use futures_util::StreamExt as _;

        let rows = self.cursor();
        futures_util::pin_mut!(rows);
        while let Some(row) = rows.next().await {
            if callback(row?).is_break() {
                break;
            }
        }
        Ok(())
    }

    /// The visitors on the site in the last five minutes.
    ///
    /// # Errors
    ///
    /// No site, and every Stats API failure.
    pub async fn realtime(&self) -> Result<i64, PlausibleError> {
        let site = self.resolve_site()?;
        self.remember("realtime", || self.api.realtime(&site)).await
    }

    /// The query, run on the Stats API v2.
    ///
    /// # Errors
    ///
    /// No site, and every Stats API failure.
    pub async fn run(&self) -> Result<QueryResult, PlausibleError> {
        let request = self.query_request()?;
        if self.cache.is_none() {
            return self.api.run_query(&request).await;
        }
        let payload: Value = self
            .remember("query", || async {
                Ok(array_or_empty(self.api.run_query(&request).await?.response().json()))
            })
            .await?;
        Ok(QueryResult::from_response(ApiResponse::json_ok(&payload)))
    }

    fn aggregate_request(&self) -> Result<AggregateRequest, PlausibleError> {
        let mut request = AggregateRequest::new(self.resolve_site()?)
            .metrics(self.resolve_metrics())
            .filters(&self.filters)
            .period(self.resolve_period())
            .compare(self.compare);
        request.start = self.start;
        request.end = self.end;
        Ok(request)
    }

    fn timeseries_request(&self) -> Result<TimeseriesRequest, PlausibleError> {
        let mut request = TimeseriesRequest::new(self.resolve_site()?)
            .metrics(self.resolve_metrics())
            .filters(&self.filters)
            .interval(self.resolve_interval())
            .period(self.resolve_period());
        request.start = self.start;
        request.end = self.end;
        Ok(request)
    }

    fn breakdown_request(&self, property: &str) -> Result<BreakdownRequest, PlausibleError> {
        let mut request = BreakdownRequest::new(self.resolve_site()?, property)
            .metrics(self.resolve_metrics())
            .filters(&self.filters)
            .interval(self.resolve_interval())
            .period(self.resolve_period())
            .page(self.page)
            .per_page(self.resolve_per_page());
        request.start = self.start;
        request.end = self.end;
        Ok(request)
    }

    // Plausible's v2 default page size is 10000, so the size goes out whenever it was set or an
    // offset is sent: `page(2)` alone still means rows 101–200.
    fn query_request(&self) -> Result<QueryRequest, PlausibleError> {
        let offset = (self.page > 1).then(|| (self.page - 1).saturating_mul(self.resolve_per_page()));
        let mut request = QueryRequest::new(self.resolve_site()?, self.resolve_metrics())
            .date_range(self.resolve_date_range())
            .dimensions(&self.dimensions)
            .filters(self.array_filters.clone())
            .order_by(self.order_by.clone())
            .include(self.include.clone());
        if self.per_page.is_some() || offset.is_some() {
            request = request.limit(self.resolve_per_page());
        }
        if let Some(offset) = offset {
            request = request.offset(offset);
        }
        Ok(request)
    }

    async fn cached_response<F, Fut>(&self, kind: &str, fetch: F) -> Result<ApiResponse, PlausibleError>
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<ApiResponse, PlausibleError>> + Send,
    {
        if self.cache.is_none() {
            return fetch().await;
        }
        let payload: Value = self
            .remember(kind, || async { Ok(array_or_empty(fetch().await?.json())) })
            .await?;
        Ok(ApiResponse::json_ok(&payload))
    }

    async fn remember<T, F, Fut>(&self, kind: &str, fetch: F) -> Result<T, PlausibleError>
    where
        T: Serialize + DeserializeOwned + Send,
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<T, PlausibleError>> + Send,
    {
        let Some((ttl, store)) = &self.cache else {
            return fetch().await;
        };
        let key = self.cache_key(kind)?;
        // The cache speaks laravel::Error; keep the crate's own error on the side.
        let failure = Mutex::new(None);
        let callback = || async {
            match fetch().await {
                Ok(value) => Ok(value),
                Err(error) => {
                    let message = error.to_string();
                    if let Ok(mut slot) = failure.lock() {
                        *slot = Some(error);
                    }
                    Err(laravel::Error::msg(message))
                }
            }
        };
        let outcome = match store {
            Some(name) => match laravel::cache::store(name) {
                Ok(repository) => repository.remember(&key, *ttl, callback).await,
                Err(error) => Err(error),
            },
            None => laravel::cache::remember(&key, *ttl, callback).await,
        };
        outcome.map_err(|error| {
            failure
                .lock()
                .ok()
                .and_then(|mut slot| slot.take())
                .unwrap_or_else(|| PlausibleError::framework(error))
        })
    }

    /// The cache key of a terminal call: `plausible:stats:` and the md5 of the query's state,
    /// JSON-encoded as PHP's `json_encode` does.
    pub(crate) fn cache_key(&self, kind: &str) -> Result<String, PlausibleError> {
        let mut state = Map::new();
        state.insert("type".to_owned(), kind.into());
        state.insert("site".to_owned(), self.resolve_site()?.into());
        state.insert("metrics".to_owned(), self.resolve_metrics().into());
        state.insert("filters".to_owned(), self.filters.clone().into());
        state.insert(
            "arrayFilters".to_owned(),
            Value::Array(self.array_filters.iter().map(Filter::to_json).collect()),
        );
        state.insert("dimensions".to_owned(), self.dimensions.clone().into());
        state.insert(
            "orderBy".to_owned(),
            Value::Array(self.order_by.iter().map(OrderBy::to_json).collect()),
        );
        state.insert("include".to_owned(), self.include.to_php_json());
        state.insert("period".to_owned(), self.period.clone().into());
        state.insert("interval".to_owned(), self.interval.clone().into());
        state.insert("start".to_owned(), self.start.map(|date| date.to_string()).into());
        state.insert("end".to_owned(), self.end.map(|date| date.to_string()).into());
        state.insert("compare".to_owned(), self.compare.into());
        state.insert("property".to_owned(), self.property.clone().into());
        state.insert("page".to_owned(), self.page.into());
        state.insert("perPage".to_owned(), self.per_page.into());
        Ok(format!(
            "plausible:stats:{}",
            php::md5(&php::json_encode(&Value::Object(state)))
        ))
    }

    fn resolve_site(&self) -> Result<String, PlausibleError> {
        self.site
            .clone()
            .or_else(crate::handles::default_site)
            .ok_or(PlausibleError::MissingSite)
    }

    fn resolve_metrics(&self) -> Vec<String> {
        if self.metrics.is_empty() {
            vec!["visitors".to_owned()]
        } else {
            self.metrics.clone()
        }
    }

    fn resolve_period(&self) -> String {
        self.period
            .clone()
            .unwrap_or_else(|| Period::ThirtyDays.as_str().to_owned())
    }

    fn resolve_interval(&self) -> String {
        self.interval.clone().unwrap_or_else(|| "date".to_owned())
    }

    fn resolve_per_page(&self) -> i64 {
        self.per_page.unwrap_or(DEFAULT_PER_PAGE)
    }

    fn resolve_date_range(&self) -> DateRange {
        if let (Some(start), Some(end)) = (self.start, self.end) {
            return DateRange::dates(start, end);
        }
        let period = self.resolve_period();
        if period == Period::Custom.as_str() {
            DateRange::Period(Period::ThirtyDays.as_str().to_owned())
        } else {
            DateRange::Period(period)
        }
    }
}

// The PHP twin caches `is_array($json) ? $json : []`.
fn array_or_empty(value: Value) -> Value {
    match value {
        Value::Object(_) | Value::Array(_) => value,
        _ => Value::Array(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;
    use serde_json::json;

    use super::*;
    use crate::PlausibleFake;
    use crate::enums::{Dimension, FilterOperator, Interval, Metric, Property};

    // The PHP twin's ContractFixturesTest "pins the stats cache keys".
    #[test]
    fn cache_keys_match_the_php_golden() {
        let golden: Value = serde_json::from_str(include_str!("../tests/goldens/contract/stats-cache.json")).unwrap();
        let fake = PlausibleFake::new();
        let api: &dyn PlausibleApi = &fake;
        let query = || api.stats().for_site("example.com");
        let full = query()
            .metrics([Metric::Visitors.as_str(), "pageviews"])
            .filter("event:page==/blog")
            .where_(Dimension::VisitBrowser, FilterOperator::Is, ["Chrome", "Firefox"])
            .dimensions([Dimension::TimeDay])
            .order_by([OrderBy::desc("visitors")])
            .include(Include::new().imports(true))
            .between(date(2026, 1, 1), date(2026, 1, 31))
            .interval(Interval::Month)
            .compare(true)
            .property(Property::VisitSource)
            .page(2)
            .per_page(50);
        let unicode = api.stats().for_site("žltý.test").filter("event:props:name==Ľalia/€");
        let period = query().period("7d").interval("date").property("visit:os");
        let actual = json!({
            "defaults_aggregate": query().cache_key("aggregate").unwrap(),
            "defaults_query": query().cache_key("query").unwrap(),
            "full": full.cache_key("breakdown").unwrap(),
            "unicode": unicode.cache_key("realtime").unwrap(),
            "period_string": period.cache_key("timeseries").unwrap(),
        });
        assert_eq!(actual, golden);
    }
}
