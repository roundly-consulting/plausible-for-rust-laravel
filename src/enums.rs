//! Plausible's closed vocabularies, with the PHP twin's backing values as their wire names.
//!
//! Every call that takes one of them also takes a plain string (`impl AsRef<str>`), as the PHP
//! twin takes `string|Metric`, so a metric or property Plausible adds later needs no release.

use std::fmt;
use std::str::FromStr;

use enums_for_rust_laravel::Helpers;
use package_toolkit_for_rust_laravel::{locale, translation};
use serde::{Deserialize, Serialize};

macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$doc:meta])* $variant:ident => $value:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Helpers)]
        pub enum $name {
            $($(#[$doc])* #[serde(rename = $value)] $variant,)*
        }

        impl $name {
            /// Every case, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The wire value.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $value,)*
                }
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($value => Ok(Self::$variant),)*
                    other => Err(format!("[{other}] is not one of: {}", [$($value),*].join(", "))),
                }
            }
        }
    };
}

wire_enum!(
    /// A metric of the Stats API.
    Metric {
        /// Unique visitors.
        Visitors => "visitors",
        /// Visits (sessions).
        Visits => "visits",
        /// Pageviews.
        Pageviews => "pageviews",
        /// Pageviews per visit.
        ViewsPerVisit => "views_per_visit",
        /// Bounce rate, in percent.
        BounceRate => "bounce_rate",
        /// Visit duration, in seconds.
        VisitDuration => "visit_duration",
        /// Events.
        Events => "events",
        /// Scroll depth, in percent.
        ScrollDepth => "scroll_depth",
        /// Conversion rate, in percent.
        ConversionRate => "conversion_rate",
        /// Group conversion rate, in percent.
        GroupConversionRate => "group_conversion_rate",
        /// Total revenue.
        TotalRevenue => "total_revenue",
        /// Average revenue.
        AverageRevenue => "average_revenue",
        /// Time on page, in seconds.
        TimeOnPage => "time_on_page",
        /// Exit rate, in percent.
        ExitRate => "exit_rate",
        /// Share of the total, in percent.
        Percentage => "percentage",
    }
);

wire_enum!(
    /// A v1 breakdown property (`Property::custom("plan")` for `event:props:plan`).
    Property {
        /// The event name.
        EventName => "event:name",
        /// The page path.
        EventPage => "event:page",
        /// The hostname.
        EventHostname => "event:hostname",
        /// The goal.
        EventGoal => "event:goal",
        /// The traffic source.
        VisitSource => "visit:source",
        /// The referrer.
        VisitReferrer => "visit:referrer",
        /// `utm_medium`.
        VisitUtmMedium => "visit:utm_medium",
        /// `utm_source`.
        VisitUtmSource => "visit:utm_source",
        /// `utm_campaign`.
        VisitUtmCampaign => "visit:utm_campaign",
        /// `utm_content`.
        VisitUtmContent => "visit:utm_content",
        /// `utm_term`.
        VisitUtmTerm => "visit:utm_term",
        /// The device type.
        VisitDevice => "visit:device",
        /// The browser.
        VisitBrowser => "visit:browser",
        /// The browser version.
        VisitBrowserVersion => "visit:browser_version",
        /// The operating system.
        VisitOs => "visit:os",
        /// The operating system version.
        VisitOsVersion => "visit:os_version",
        /// The country.
        VisitCountry => "visit:country",
        /// The region.
        VisitRegion => "visit:region",
        /// The city.
        VisitCity => "visit:city",
        /// The entry page.
        VisitEntryPage => "visit:entry_page",
        /// The exit page.
        VisitExitPage => "visit:exit_page",
    }
);

wire_enum!(
    /// A Stats API v2 dimension (`Dimension::custom("plan")` for `event:props:plan`).
    Dimension {
        /// The event name.
        EventName => "event:name",
        /// The page path.
        EventPage => "event:page",
        /// The hostname.
        EventHostname => "event:hostname",
        /// The goal.
        EventGoal => "event:goal",
        /// The traffic source.
        VisitSource => "visit:source",
        /// The referrer.
        VisitReferrer => "visit:referrer",
        /// The acquisition channel.
        VisitChannel => "visit:channel",
        /// `utm_medium`.
        VisitUtmMedium => "visit:utm_medium",
        /// `utm_source`.
        VisitUtmSource => "visit:utm_source",
        /// `utm_campaign`.
        VisitUtmCampaign => "visit:utm_campaign",
        /// `utm_content`.
        VisitUtmContent => "visit:utm_content",
        /// `utm_term`.
        VisitUtmTerm => "visit:utm_term",
        /// The device type.
        VisitDevice => "visit:device",
        /// The browser.
        VisitBrowser => "visit:browser",
        /// The browser version.
        VisitBrowserVersion => "visit:browser_version",
        /// The operating system.
        VisitOs => "visit:os",
        /// The operating system version.
        VisitOsVersion => "visit:os_version",
        /// The country.
        VisitCountry => "visit:country",
        /// The region.
        VisitRegion => "visit:region",
        /// The city.
        VisitCity => "visit:city",
        /// The entry page.
        VisitEntryPage => "visit:entry_page",
        /// The exit page.
        VisitExitPage => "visit:exit_page",
        /// Hourly buckets.
        TimeHour => "time:hour",
        /// Daily buckets.
        TimeDay => "time:day",
        /// Weekly buckets.
        TimeWeek => "time:week",
        /// Monthly buckets.
        TimeMonth => "time:month",
    }
);

wire_enum!(
    /// A reporting period.
    Period {
        /// Today.
        Day => "day",
        /// The last 7 days.
        SevenDays => "7d",
        /// The last 30 days.
        ThirtyDays => "30d",
        /// This month.
        Month => "month",
        /// The last 6 months.
        SixMonths => "6mo",
        /// The last 12 months.
        TwelveMonths => "12mo",
        /// This year (sent to v1 as a custom range from January 1st).
        Year => "year",
        /// All time (v2 only).
        All => "all",
        /// A custom date range.
        Custom => "custom",
    }
);

wire_enum!(
    /// A timeseries or breakdown interval.
    Interval {
        /// Minutes.
        Minute => "minute",
        /// Hours.
        Hour => "hour",
        /// Days.
        Date => "date",
        /// Weeks.
        Week => "week",
        /// Months.
        Month => "month",
    }
);

wire_enum!(
    /// A Stats API v2 filter operator.
    FilterOperator {
        /// Equals one of the values.
        Is => "is",
        /// Equals none of the values.
        IsNot => "is_not",
        /// Contains one of the values.
        Contains => "contains",
        /// Contains none of the values.
        ContainsNot => "contains_not",
        /// Matches one of the regular expressions.
        Matches => "matches",
        /// Matches none of the regular expressions.
        MatchesNot => "matches_not",
        /// All of the nested filters.
        And => "and",
        /// Any of the nested filters.
        Or => "or",
        /// Not the nested filter.
        Not => "not",
        /// The visitor has done the nested filter.
        HasDone => "has_done",
        /// The visitor hasn't done the nested filter.
        HasNotDone => "has_not_done",
    }
);

wire_enum!(
    /// A goal's kind.
    GoalType {
        /// A custom event goal.
        Event => "event",
        /// A pageview goal.
        Page => "page",
    }
);

impl Property {
    /// The property of a custom event prop: `event:props:{name}`.
    pub fn custom(name: &str) -> String {
        format!("event:props:{name}")
    }

    /// The human name, through the application's translations (`Visit Source`).
    pub fn readable(self) -> String {
        readable(self.name())
    }
}

impl Dimension {
    /// The dimension of a custom event prop: `event:props:{name}`.
    pub fn custom(name: &str) -> String {
        format!("event:props:{name}")
    }

    /// The human name, through the application's translations (`Visit Source`).
    pub fn readable(self) -> String {
        readable(self.name())
    }
}

impl Period {
    /// The human name, through the application's translations (`Seven Days`).
    pub fn readable(self) -> String {
        readable(self.name())
    }
}

// The PHP twin's readable(): __(Str::headline($this->name)).
fn readable(name: &str) -> String {
    let headline = enums_for_rust_laravel::headline(name);
    translation::get_in(&locale::current(), &headline).unwrap_or(headline)
}
