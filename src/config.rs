//! The `plausible` settings, read from the PHP twin's environment variables.

use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

use http_client_rate_limits_for_rust_laravel::Timespan;
use laravel::config::Section;
use laravel::context::Context;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use package_toolkit_for_rust_laravel::config::Secret;

/// The `plausible` settings. Blank values (`KEY=`, or only whitespace) mean "not set" and take
/// the default; a value of the wrong shape (`PLAUSIBLE_TIMEOUT=five`, an `hourly` window) stops
/// the application at boot, naming the variable. Booleans read `true/false`, `1/0`, `on/off`,
/// `yes/no`.
#[derive(Clone, Debug, Section)]
pub struct PlausibleConfig {
    /// The base URL of your Plausible instance, Cloud or self-hosted (`PLAUSIBLE_URL`).
    #[env("PLAUSIBLE_URL")]
    pub url: Option<String>,

    /// The API key sent as a Bearer token to the Stats and Sites APIs (`PLAUSIBLE_API_KEY`).
    /// Event capture never sends it.
    #[env("PLAUSIBLE_API_KEY")]
    pub key: Option<Secret>,

    /// The default site (domain) for calls that don't name one (`PLAUSIBLE_SITE`).
    #[env("PLAUSIBLE_SITE")]
    pub site: Option<String>,

    /// Seconds a request (its whole body included) may take (`PLAUSIBLE_TIMEOUT`, at least 1;
    /// default 10).
    #[env("PLAUSIBLE_TIMEOUT", default = "")]
    pub timeout: Blankable<NonZeroU32>,

    /// Retries of a failed connection or a `5xx` after the first attempt (`PLAUSIBLE_RETRY_TIMES`,
    /// default 0: off). A timed-out event capture is never retried.
    #[env("PLAUSIBLE_RETRY_TIMES", default = "")]
    pub retry_times: Blankable<u32>,

    /// Milliseconds between retries (`PLAUSIBLE_RETRY_SLEEP`, default 100).
    #[env("PLAUSIBLE_RETRY_SLEEP", default = "")]
    pub retry_sleep_ms: Blankable<u64>,

    /// Pace Stats API requests (`PLAUSIBLE_STATS_RATELIMIT_ENABLED`, default on).
    #[env("PLAUSIBLE_STATS_RATELIMIT_ENABLED", default = "")]
    pub stats_rate_limit_enabled: Blankable<Flag>,
    /// Folds several application instances sharing one API key into one Stats API window
    /// (`PLAUSIBLE_RATELIMIT_OWNER`, shared by the three surfaces; default `app`).
    #[env("PLAUSIBLE_RATELIMIT_OWNER")]
    pub stats_rate_limit_owner: Option<String>,
    /// Stats API requests per window (`PLAUSIBLE_STATS_RATELIMIT`, default 600).
    #[env("PLAUSIBLE_STATS_RATELIMIT", default = "")]
    pub stats_rate_limit: Blankable<NonZeroU32>,
    /// The Stats API window (`PLAUSIBLE_STATS_RATELIMIT_PER`: second, minute, hour or day;
    /// default hour).
    #[env("PLAUSIBLE_STATS_RATELIMIT_PER", default = "")]
    pub stats_rate_limit_per: Blankable<Timespan>,
    /// Honour Plausible's `Retry-After` on the Stats API (`PLAUSIBLE_STATS_RATELIMIT_ADAPTIVE`,
    /// default on).
    #[env("PLAUSIBLE_STATS_RATELIMIT_ADAPTIVE", default = "")]
    pub stats_rate_limit_adaptive: Blankable<Flag>,
    /// Fail fast past this many milliseconds of waiting instead of pacing
    /// (`PLAUSIBLE_STATS_RATELIMIT_MAX_WAIT`).
    #[env("PLAUSIBLE_STATS_RATELIMIT_MAX_WAIT", default = "")]
    pub stats_rate_limit_max_wait_ms: Blankable<u64>,
    /// Milliseconds of random spread added to each wait (`PLAUSIBLE_STATS_RATELIMIT_JITTER`).
    #[env("PLAUSIBLE_STATS_RATELIMIT_JITTER", default = "")]
    pub stats_rate_limit_jitter_ms: Blankable<u64>,
    /// A separate Stats API budget per site (`PLAUSIBLE_STATS_RATELIMIT_PER_SITE`, default off).
    #[env("PLAUSIBLE_STATS_RATELIMIT_PER_SITE", default = "")]
    pub stats_rate_limit_per_site: Blankable<Flag>,

    /// Pace Events API requests (`PLAUSIBLE_EVENTS_RATELIMIT_ENABLED`, default on).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_ENABLED", default = "")]
    pub events_rate_limit_enabled: Blankable<Flag>,
    /// Folds several application instances sharing one API key into one Events API window
    /// (`PLAUSIBLE_RATELIMIT_OWNER`, shared by the three surfaces; default `app`).
    #[env("PLAUSIBLE_RATELIMIT_OWNER")]
    pub events_rate_limit_owner: Option<String>,
    /// Events API requests per window (`PLAUSIBLE_EVENTS_RATELIMIT`, default 6000).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT", default = "")]
    pub events_rate_limit: Blankable<NonZeroU32>,
    /// The Events API window (`PLAUSIBLE_EVENTS_RATELIMIT_PER`, default minute).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_PER", default = "")]
    pub events_rate_limit_per: Blankable<Timespan>,
    /// Honour `Retry-After` on the Events API (`PLAUSIBLE_EVENTS_RATELIMIT_ADAPTIVE`, default on).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_ADAPTIVE", default = "")]
    pub events_rate_limit_adaptive: Blankable<Flag>,
    /// The Events API max wait in milliseconds (`PLAUSIBLE_EVENTS_RATELIMIT_MAX_WAIT`).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_MAX_WAIT", default = "")]
    pub events_rate_limit_max_wait_ms: Blankable<u64>,
    /// The Events API jitter in milliseconds (`PLAUSIBLE_EVENTS_RATELIMIT_JITTER`).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_JITTER", default = "")]
    pub events_rate_limit_jitter_ms: Blankable<u64>,
    /// A separate Events API budget per site (`PLAUSIBLE_EVENTS_RATELIMIT_PER_SITE`, default on).
    #[env("PLAUSIBLE_EVENTS_RATELIMIT_PER_SITE", default = "")]
    pub events_rate_limit_per_site: Blankable<Flag>,

    /// Pace Sites API requests: sites, goals, shared links (`PLAUSIBLE_SITES_RATELIMIT_ENABLED`,
    /// default on).
    #[env("PLAUSIBLE_SITES_RATELIMIT_ENABLED", default = "")]
    pub sites_rate_limit_enabled: Blankable<Flag>,
    /// Folds several application instances sharing one API key into one Sites API window
    /// (`PLAUSIBLE_RATELIMIT_OWNER`, shared by the three surfaces; default `app`).
    #[env("PLAUSIBLE_RATELIMIT_OWNER")]
    pub sites_rate_limit_owner: Option<String>,
    /// Sites API requests per window (`PLAUSIBLE_SITES_RATELIMIT`, default 60).
    #[env("PLAUSIBLE_SITES_RATELIMIT", default = "")]
    pub sites_rate_limit: Blankable<NonZeroU32>,
    /// The Sites API window (`PLAUSIBLE_SITES_RATELIMIT_PER`, default hour).
    #[env("PLAUSIBLE_SITES_RATELIMIT_PER", default = "")]
    pub sites_rate_limit_per: Blankable<Timespan>,
    /// Honour `Retry-After` on the Sites API (`PLAUSIBLE_SITES_RATELIMIT_ADAPTIVE`, default on).
    #[env("PLAUSIBLE_SITES_RATELIMIT_ADAPTIVE", default = "")]
    pub sites_rate_limit_adaptive: Blankable<Flag>,
    /// The Sites API max wait in milliseconds (`PLAUSIBLE_SITES_RATELIMIT_MAX_WAIT`).
    #[env("PLAUSIBLE_SITES_RATELIMIT_MAX_WAIT", default = "")]
    pub sites_rate_limit_max_wait_ms: Blankable<u64>,
    /// The Sites API jitter in milliseconds (`PLAUSIBLE_SITES_RATELIMIT_JITTER`).
    #[env("PLAUSIBLE_SITES_RATELIMIT_JITTER", default = "")]
    pub sites_rate_limit_jitter_ms: Blankable<u64>,
    /// A separate Sites API budget per site (`PLAUSIBLE_SITES_RATELIMIT_PER_SITE`, default off).
    #[env("PLAUSIBLE_SITES_RATELIMIT_PER_SITE", default = "")]
    pub sites_rate_limit_per_site: Blankable<Flag>,

    /// Capture tracked pageviews and model events on the queue, off the response path
    /// (`PLAUSIBLE_TRACKING_QUEUE`, default on).
    #[env("PLAUSIBLE_TRACKING_QUEUE", default = "")]
    pub tracking_queue: Blankable<Flag>,
    /// The visitor's user agent when no request is in scope (`PLAUSIBLE_TRACKING_USER_AGENT`,
    /// default `PlausibleForLaravel`).
    #[env("PLAUSIBLE_TRACKING_USER_AGENT")]
    pub tracking_user_agent: Option<String>,
    /// The visitor's IP address when no request is in scope (`PLAUSIBLE_TRACKING_IP`, default
    /// `127.0.0.1`).
    #[env("PLAUSIBLE_TRACKING_IP")]
    pub tracking_ip_address: Option<String>,

    /// The tracking script's `data-domain`; unset: the default site (`PLAUSIBLE_SCRIPT_DOMAIN`).
    #[env("PLAUSIBLE_SCRIPT_DOMAIN")]
    pub script_domain: Option<String>,
    /// The tracking script's URL (`PLAUSIBLE_SCRIPT_SRC`, default
    /// `https://plausible.io/js/script.js`).
    #[env("PLAUSIBLE_SCRIPT_SRC")]
    pub script_src: Option<String>,

    /// The application's time zone (`APP_TIMEZONE`, the PHP `app.timezone`; default `UTC`): the
    /// day "today", "yesterday", "this year" and open custom ranges end on. Laravel Rust keeps no
    /// application zone, so the crate reads the variable itself; an unknown zone stops the boot.
    #[env("APP_TIMEZONE", default = "UTC")]
    pub app_timezone: String,
}

/// The three API surfaces, each with its own rate-limit bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Stats,
    Events,
    Sites,
}

impl Surface {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Stats => "stats",
            Self::Events => "events",
            Self::Sites => "sites",
        }
    }
}

/// One surface's rate-limit bucket, resolved from the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bucket {
    pub(crate) key: String,
    pub(crate) limit: u32,
    pub(crate) per: Timespan,
    pub(crate) adaptive: bool,
    pub(crate) max_wait_ms: Option<u64>,
    pub(crate) jitter_ms: Option<u64>,
}

impl PlausibleConfig {
    /// The running application's settings; the defaults outside one. Never panics.
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// The instance URL, when set.
    pub fn url(&self) -> Option<&str> {
        present(self.url.as_deref())
    }

    /// The API key, when set.
    pub fn key(&self) -> Option<&str> {
        present(self.key.as_ref().map(Secret::expose))
    }

    /// The default site, when set.
    pub fn site(&self) -> Option<&str> {
        present(self.site.as_deref())
    }

    /// The request timeout in seconds.
    pub fn timeout_seconds(&self) -> u32 {
        self.timeout.0.map_or(10, NonZeroU32::get)
    }

    /// Retries after the first attempt.
    pub fn retry_times(&self) -> u32 {
        self.retry_times.0.unwrap_or(0)
    }

    /// Milliseconds between retries.
    pub fn retry_sleep_ms(&self) -> u64 {
        self.retry_sleep_ms.0.unwrap_or(100)
    }

    /// Whether tracked pageviews and model events go through the queue.
    pub fn tracking_queue(&self) -> bool {
        self.tracking_queue.0.is_none_or(|flag| flag.0)
    }

    /// The fallback visitor user agent.
    pub fn tracking_user_agent(&self) -> &str {
        present(self.tracking_user_agent.as_deref()).unwrap_or("PlausibleForLaravel")
    }

    /// The fallback visitor IP address.
    pub fn tracking_ip_address(&self) -> &str {
        present(self.tracking_ip_address.as_deref()).unwrap_or("127.0.0.1")
    }

    /// The tracking script's `data-domain` override, when set.
    pub fn script_domain(&self) -> Option<&str> {
        present(self.script_domain.as_deref())
    }

    /// The tracking script's URL.
    pub fn script_src(&self) -> &str {
        present(self.script_src.as_deref()).unwrap_or("https://plausible.io/js/script.js")
    }

    /// The application's time zone: `UTC` when blank, `None` when the name is no IANA zone (the
    /// boot refuses that).
    pub fn time_zone(&self) -> Option<TimeZone> {
        let name = self.app_timezone.trim();
        if name.is_empty() {
            return Some(TimeZone::UTC);
        }
        TimeZone::get(name).ok()
    }

    /// The surfaces whose rate limiting is on, as the PHP `about` line lists them.
    pub fn throttled_surfaces(&self) -> Vec<&'static str> {
        [Surface::Stats, Surface::Events, Surface::Sites]
            .into_iter()
            .filter(|surface| self.limits(*surface).enabled.0.is_none_or(|flag| flag.0))
            .map(Surface::as_str)
            .collect()
    }

    /// The rate-limit bucket of `surface` for a request about `site`; `None` when the surface
    /// isn't throttled. The key is `plausible:{surface}:{owner}:{host}[:{site}]`.
    pub(crate) fn bucket(&self, surface: Surface, site: Option<&str>) -> Option<Bucket> {
        let limits = self.limits(surface);
        if !limits.enabled.0.is_none_or(|flag| flag.0) {
            return None;
        }
        let (default_per, default_limit, default_per_site) = match surface {
            Surface::Events => (Timespan::Minute, 6000, true),
            Surface::Sites => (Timespan::Hour, 60, false),
            Surface::Stats => (Timespan::Hour, 600, false),
        };
        let owner = present(limits.owner).unwrap_or("app");
        let host = self
            .url
            .as_deref()
            .and_then(crate::php::url_host)
            .unwrap_or_else(|| "plausible.io".to_owned());
        let mut key = format!("plausible:{}:{owner}:{host}", surface.as_str());
        if limits.per_site.0.map_or(default_per_site, |flag| flag.0)
            && let Some(site) = site.filter(|site| !site.is_empty())
        {
            key.push(':');
            key.push_str(site);
        }
        Some(Bucket {
            key,
            limit: limits.limit.0.map_or(default_limit, NonZeroU32::get),
            per: limits.per.0.unwrap_or(default_per),
            adaptive: limits.adaptive.0.is_none_or(|flag| flag.0),
            max_wait_ms: limits.max_wait_ms.0,
            jitter_ms: limits.jitter_ms.0,
        })
    }

    fn limits(&self, surface: Surface) -> Limits<'_> {
        match surface {
            Surface::Stats => Limits {
                enabled: &self.stats_rate_limit_enabled,
                owner: self.stats_rate_limit_owner.as_deref(),
                limit: &self.stats_rate_limit,
                per: &self.stats_rate_limit_per,
                adaptive: &self.stats_rate_limit_adaptive,
                max_wait_ms: &self.stats_rate_limit_max_wait_ms,
                jitter_ms: &self.stats_rate_limit_jitter_ms,
                per_site: &self.stats_rate_limit_per_site,
            },
            Surface::Events => Limits {
                enabled: &self.events_rate_limit_enabled,
                owner: self.events_rate_limit_owner.as_deref(),
                limit: &self.events_rate_limit,
                per: &self.events_rate_limit_per,
                adaptive: &self.events_rate_limit_adaptive,
                max_wait_ms: &self.events_rate_limit_max_wait_ms,
                jitter_ms: &self.events_rate_limit_jitter_ms,
                per_site: &self.events_rate_limit_per_site,
            },
            Surface::Sites => Limits {
                enabled: &self.sites_rate_limit_enabled,
                owner: self.sites_rate_limit_owner.as_deref(),
                limit: &self.sites_rate_limit,
                per: &self.sites_rate_limit_per,
                adaptive: &self.sites_rate_limit_adaptive,
                max_wait_ms: &self.sites_rate_limit_max_wait_ms,
                jitter_ms: &self.sites_rate_limit_jitter_ms,
                per_site: &self.sites_rate_limit_per_site,
            },
        }
    }
}

struct Limits<'a> {
    enabled: &'a Blankable<Flag>,
    owner: Option<&'a str>,
    limit: &'a Blankable<NonZeroU32>,
    per: &'a Blankable<Timespan>,
    adaptive: &'a Blankable<Flag>,
    max_wait_ms: &'a Blankable<u64>,
    jitter_ms: &'a Blankable<u64>,
    per_site: &'a Blankable<Flag>,
}

/// The value when it is a non-blank string (`PlausibleConfig::present()` in PHP): `None` for
/// unset, empty or whitespace-only.
pub(crate) fn present(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

/// A setting that may be left blank: `KEY=`, whitespace, `null` or `empty` reads as not set
/// (`None`), anything else must parse as `T` (surrounding whitespace ignored).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Blankable<T>(pub Option<T>);

impl<T: FromStr> FromStr for Blankable<T>
where
    T::Err: fmt::Display,
{
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        // Laravel's env() reads `null` and `empty` (bare or in parentheses) as unset.
        if value.is_empty()
            || ["null", "(null)", "empty", "(empty)"]
                .iter()
                .any(|blank| value.eq_ignore_ascii_case(blank))
        {
            return Ok(Self(None));
        }
        value
            .parse()
            .map(|parsed| Self(Some(parsed)))
            .map_err(|error: T::Err| error.to_string())
    }
}

// The derive's `default = ""`: a blank default is unset.
impl<T: FromStr> From<&str> for Blankable<T>
where
    T::Err: fmt::Display,
{
    fn from(value: &str) -> Self {
        value.parse().unwrap_or(Self(None))
    }
}

impl<T: fmt::Display> fmt::Display for Blankable<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(value) => value.fmt(formatter),
            None => Ok(()),
        }
    }
}

/// A boolean setting: `true/1/on/yes` or `false/0/off/no`, in any letter case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flag(pub bool);

impl FromStr for Flag {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "on" | "yes" | "(true)" => Ok(Self(true)),
            "false" | "0" | "off" | "no" | "(false)" => Ok(Self(false)),
            other => Err(format!(
                "[{other}] is not a boolean (use true/false, 1/0, on/off or yes/no)"
            )),
        }
    }
}

impl fmt::Display for Flag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(if self.0 { "true" } else { "false" })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn bucket(config: &PlausibleConfig, surface: Surface, site: Option<&str>) -> Value {
        match config.bucket(surface, site) {
            None => json!({"enabled": false}),
            Some(bucket) => json!({
                "key": bucket.key,
                "limit": bucket.limit,
                "per": bucket.per.as_str(),
                "adaptive": bucket.adaptive,
                "max_wait": bucket.max_wait_ms,
                "jitter": bucket.jitter_ms.unwrap_or(0),
            }),
        }
    }

    fn parse<T: FromStr>(value: &str) -> Blankable<T>
    where
        T::Err: fmt::Display,
    {
        value.parse().unwrap()
    }

    const SURFACES: [Surface; 3] = [Surface::Stats, Surface::Events, Surface::Sites];

    // The PHP twin's ContractFixturesTest "pins the rate-limit buckets", setting for setting.
    #[test]
    fn buckets_match_the_php_golden() {
        let golden: Value = serde_json::from_str(include_str!("../tests/goldens/contract/rate-limits.json")).unwrap();

        let mut config = PlausibleConfig {
            url: Some("https://plausible.test".to_owned()),
            ..PlausibleConfig::default()
        };
        for surface in SURFACES {
            let actual = json!([
                bucket(&config, surface, Some("example.com")),
                bucket(&config, surface, None)
            ]);
            assert_eq!(actual, golden["defaults"][surface.as_str()], "{surface:?}");
        }

        config.url = Some("https://analytics.example.org:8443/base".to_owned());
        config.stats_rate_limit_enabled = parse("yes");
        config.stats_rate_limit_owner = Some("tenant-7".to_owned());
        config.stats_rate_limit = parse("120");
        config.stats_rate_limit_per = parse("minute");
        config.stats_rate_limit_adaptive = parse("off");
        config.stats_rate_limit_max_wait_ms = parse("2500");
        config.stats_rate_limit_jitter_ms = parse("40");
        config.stats_rate_limit_per_site = parse("on");
        config.events_rate_limit_enabled = parse("off");
        config.sites_rate_limit_owner = Some("  ".to_owned());
        config.sites_rate_limit = parse("null");
        config.sites_rate_limit_per = parse("");
        config.sites_rate_limit_max_wait_ms = parse("");
        config.sites_rate_limit_jitter_ms = parse("null");
        config.sites_rate_limit_per_site = parse("false");
        for surface in SURFACES {
            let actual = json!([
                bucket(&config, surface, Some("example.com")),
                bucket(&config, surface, None),
                bucket(&config, surface, Some("")),
            ]);
            assert_eq!(actual, golden["custom"][surface.as_str()], "{surface:?}");
        }

        let hostless = PlausibleConfig {
            url: Some("not a url".to_owned()),
            ..PlausibleConfig::default()
        };
        assert_eq!(
            bucket(&hostless, Surface::Sites, Some("example.com")),
            golden["hostless"]
        );
    }

    #[test]
    fn blank_settings_read_as_unset() {
        for blank in ["", "  ", "null", "(NULL)", "empty", "(empty)"] {
            assert_eq!(parse::<u32>(blank), Blankable(None), "{blank:?}");
        }
        assert_eq!(parse::<u32>(" 7 "), Blankable(Some(7)));
        assert!("x".parse::<Blankable<u32>>().is_err());
        assert!("maybe".parse::<Flag>().is_err());
        assert_eq!(Blankable::<u32>::from("bad"), Blankable(None));
        assert_eq!(Blankable(Some(Flag(true))).to_string(), "true");
        assert_eq!(Blankable::<Flag>(None).to_string(), "");
    }
}

/// Today in the application's time zone (the PHP `today()`, which Carbon takes in `app.timezone`).
///
/// # Panics
///
/// Outside a running application, as `laravel::now()` does.
pub(crate) fn today() -> Date {
    let zone = PlausibleConfig::current().time_zone().unwrap_or(TimeZone::UTC);
    laravel::now().with_time_zone(zone).date()
}
