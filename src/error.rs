//! The crate's error.
//!
//! The messages are the PHP twin's exception messages, word for word (pinned by the
//! `errors.json` golden). They are operator-facing, so they stay English. No message, and no
//! `Debug` output, ever carries the API key.

use std::time::Duration;

use http_client_rate_limits_for_rust_laravel::RateLimitError;
use package_toolkit_for_rust_laravel::retry_after::RetryAfter;

/// A failure from Laravel (the queue, the cache or a view).
pub type BoxedError = Box<dyn std::error::Error + Send + Sync>;

/// Everything that can go wrong talking to Plausible.
#[derive(Debug, thiserror::Error, laravel::errors::Status)]
pub enum PlausibleError {
    /// `PLAUSIBLE_URL` isn't set.
    #[error(
        "Missing Plausible URL. Set `PLAUSIBLE_URL` (or `plausible.url`) to your Plausible instance base URL, e.g. https://plausible.io"
    )]
    #[status(500)]
    MissingUrl,
    /// `PLAUSIBLE_API_KEY` isn't set, and the Stats or Sites API needs it.
    #[error(
        "Missing Plausible API key. The Stats and Sites APIs need one: set `PLAUSIBLE_API_KEY` (or `plausible.key`) to an API key from your Plausible account."
    )]
    #[status(500)]
    MissingKey,
    /// No site was given and `PLAUSIBLE_SITE` isn't set.
    #[error(
        "No site given and no default configured. Pass a site to the call or set `PLAUSIBLE_SITE` (or `plausible.site`) to a default domain."
    )]
    #[status(500)]
    MissingSite,
    /// A breakdown without a property.
    #[error(
        "No breakdown property given. Pass one to breakdown(), cursor() or each(), or set it with property(), e.g. Property::VisitSource."
    )]
    #[status(500)]
    MissingProperty,
    /// An event capture without a visitor (user agent and IP address).
    #[error(
        "Unique visitor identifier required to properly capture visitors. Use `setVisitor` method before `capture`. For more info see: https://plausible.io/docs/events-api#unique-visitor-tracking"
    )]
    #[status(500)]
    VisitorRequired,
    /// The `all` period on a v1 endpoint.
    #[error(
        "The `all` period is not supported by the v1 Stats API (aggregate(), timeseries(), breakdown()). Use run(), the Stats API v2, which accepts allTime()."
    )]
    #[status(422)]
    AllTimeOnV1,
    /// A timeseries interval the v1 endpoint doesn't accept.
    #[error(
        "The v1 timeseries endpoint accepts only the `date` and `month` intervals, not [{interval}]. For hourly or weekly buckets use run(), the Stats API v2, with Dimension::TimeHour or Dimension::TimeWeek."
    )]
    #[status(422)]
    TimeseriesInterval {
        /// The interval given.
        interval: String,
    },
    /// A site update that tries to change the timezone.
    #[error(
        "Plausible's Sites API cannot change a site's timezone: PUT /api/v1/sites/:site_id accepts only a new `domain` and ignores `timezone`. Change the timezone in the site settings on Plausible instead."
    )]
    #[status(422)]
    SiteTimezone,
    /// A site update without a new domain.
    #[error("A site update needs a new `domain`, the only field Plausible's PUT /api/v1/sites/:site_id changes.")]
    #[status(422)]
    EmptySiteUpdate,
    /// A revenue currency that isn't a registered ISO 4217 code.
    #[error("Invalid revenue currency [{currency}]. Use a 3-letter ISO 4217 code, e.g. EUR.")]
    #[status(422)]
    InvalidRevenueCurrency {
        /// The code given.
        currency: String,
    },
    /// A revenue amount money can't read.
    #[error("Invalid revenue amount [{input}]: {reason}")]
    #[status(422)]
    InvalidRevenueAmount {
        /// The amount given.
        input: String,
        /// Why money refused it.
        reason: String,
    },
    /// The client-side budget would make the request wait longer than its max wait.
    #[error("Rate limit for [{key}] exceeded. Retry in {retry_after_seconds} second(s).")]
    #[status(429)]
    RateLimitExceeded {
        /// The bucket's key.
        key: String,
        /// Whole seconds until a slot frees up (rounded up).
        retry_after_seconds: u64,
    },
    /// Plausible answered with a `4xx` or `5xx` status (Laravel's `RequestException` message).
    #[error("{}", request_failed(*.status, .summary.as_deref()))]
    #[status(502)]
    RequestFailed {
        /// The status.
        status: u16,
        /// Guzzle's summary of the body: its first 120 bytes, `None` when empty or not text.
        summary: Option<String>,
    },
    /// No answer arrived within `PLAUSIBLE_TIMEOUT`, its body included.
    #[error("Plausible did not answer within {seconds} second(s).")]
    #[status(504)]
    TimedOut {
        /// The timeout.
        seconds: u32,
    },
    /// The response body is larger than the crate reads.
    #[error("The Plausible response is larger than {max_bytes} bytes.")]
    #[status(502)]
    ResponseTooLarge {
        /// The cap.
        max_bytes: usize,
    },
    /// A response the crate can't read (a timeseries date that isn't one).
    #[error("Plausible answered with an unreadable response: {reason}")]
    #[status(502)]
    InvalidResponse {
        /// What is wrong.
        reason: String,
    },
    /// A site or goal id of `.` or `..`, which Laravel Rust's HTTP client would resolve as a
    /// relative path segment instead of sending.
    #[error("The id [{id}] can't be sent as a URL path segment: `.` and `..` would change the endpoint.")]
    #[status(422)]
    DotSegment {
        /// The id given.
        id: String,
    },
    /// The request couldn't connect, or the HTTP client refused it.
    #[error(transparent)]
    #[status(502)]
    Http(#[from] laravel::http::client::Error),
    /// The rate limiter failed (its store, or a queued job it handed back to the queue).
    #[error(transparent)]
    #[status(503)]
    RateLimiter(RateLimitError),
    /// The queue, the cache, a view or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(#[source] BoxedError),
}

fn request_failed(status: u16, summary: Option<&str>) -> String {
    match summary {
        Some(summary) => format!("HTTP request returned status code {status}:\n{summary}\n"),
        None => format!("HTTP request returned status code {status}"),
    }
}

impl PlausibleError {
    pub(crate) fn framework(error: impl Into<laravel::Error>) -> Self {
        Self::Framework(error.into().into())
    }

    /// The error a rate-limiter failure becomes: an exhausted budget is the crate's own
    /// [`PlausibleError::RateLimitExceeded`] (with whole seconds, rounded up), the rest pass
    /// through.
    pub(crate) fn from_rate_limit(error: RateLimitError) -> Self {
        match error {
            RateLimitError::RateLimitExceeded { key, delay_ms, .. } => Self::RateLimitExceeded {
                key,
                retry_after_seconds: u64::try_from(delay_ms.max(0)).unwrap_or(0).div_ceil(1000),
            },
            RateLimitError::Http(error) => Self::Http(error),
            other => Self::RateLimiter(other),
        }
    }

    /// The status of a [`PlausibleError::RequestFailed`].
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::RequestFailed { status, .. } => Some(*status),
            _ => None,
        }
    }
}

impl RetryAfter for PlausibleError {
    fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimitExceeded {
                retry_after_seconds, ..
            } => Some(Duration::from_secs(*retry_after_seconds)),
            _ => None,
        }
    }
}
