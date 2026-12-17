# Changelog

All notable changes to `plausible-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 line of package-toolkit, enums,
  money and http-client-rate-limits.

## 0.1.0 - 2026-12-16

- The Stats API: realtime visitors, aggregates, timeseries and breakdowns (v1) and queries (v2),
  typed results, and a fluent query builder with period shortcuts, `where`/`or_where` filters,
  breakdown cursors and caching.
- The Events API: pageviews and custom events with props and revenue (via money), captured at
  once, queued, or as a `plausible:capture` batch.
- The Sites API: sites, goals and shared links, with cursor pagination.
- Client-side rate limits per surface (http-client-rate-limits), retries, a timeout that covers
  the body, and a 16 MiB response cap.
- The `track_pageview` middleware, `Trackable` models, the tracking-script view and
  `plausible_script()` template function, the `plausible:health` command, and `PlausibleFake`.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`).

### Fixed

- Timeseries dates without an offset are read in the application's time zone (`APP_TIMEZONE`),
  as the PHP twin's `Carbon::parse` reads them, not in UTC.
- A JSON list (or object) given to `where_`/`or_where`/`Filter::condition` is the filter's value
  list, as PHP's `array_values` makes it, not a one-item list holding the list.
- `PlausibleFake` refuses an all-time v1 query or an unsupported timeseries interval before it
  records it, as PHP refuses the request when it's built.
- `PlausibleFake::capture_many_queued` stays offline: its batch jobs send nothing while the fake is
  bound, as the PHP fake's faked HTTP client keeps them offline.
