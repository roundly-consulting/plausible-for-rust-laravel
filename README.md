<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/plausible-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=plausible-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/plausible-for-rust-laravel/main/art/hero.png" alt="Plausible for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/plausible-for-rust-laravel"><img src="https://img.shields.io/crates/v/plausible-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/plausible-for-rust-laravel"><img src="https://img.shields.io/docsrs/plausible-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/plausible-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/plausible-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/plausible-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/plausible-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=plausible-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Plausible for Rust Laravel

Plausible Analytics for Laravel Rust: query the Stats API with a fluent, cacheable builder,
send server-side pageviews and goal events (with revenue), manage sites, goals and shared
links, and render the tracking script, all paced by client-side rate limits.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add plausible-for-rust-laravel
cargo add http-client-rate-limits-for-rust-laravel   # its provider paces the API calls
cargo add money-for-rust-laravel   # only for revenue amounts
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql` or
`database-sqlite`) completes the build.

Set `PLAUSIBLE_URL` (e.g. `https://plausible.io`), `PLAUSIBLE_API_KEY` and `PLAUSIBLE_SITE`.

## Usage

Register the providers, then use the package through its helper:

```rust
use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use plausible_for_rust_laravel::enums::{Metric, Property};
use plausible_for_rust_laravel::{PlausibleServiceProvider, plausible};

Application::configure().with_providers(|providers| {
    providers.add(HttpClientRateLimitsServiceProvider); // the API rate limits run on it
    providers.add(PlausibleServiceProvider);
});

// Anywhere in a request, job or command:
let plausible = plausible().await?;

// Visitors and pageviews of the last 7 days.
let week = plausible.stats().query()
    .metrics([Metric::Visitors, Metric::Pageviews])
    .last_7_days()
    .aggregate()
    .await?;
let visitors = week.metric(Metric::Visitors);

// The top traffic sources, one page of a breakdown.
let sources = plausible.stats().query().property(Property::VisitSource).breakdown().await?;

// A server-side goal event, as the visitor who triggered it.
plausible.events()
    .set_visitor(user_agent, ip_address)
    .event("Signup", "https://example.com/register")
    .prop("plan", "pro")
    .send()
    .await?;
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/plausible-for-rust-laravel](https://roundly-consulting.com/open-source/docs/plausible-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=plausible-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=plausible-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=plausible-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
