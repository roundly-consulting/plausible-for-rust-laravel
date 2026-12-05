use std::sync::Arc;

use http_client_rate_limits_for_rust_laravel::RateLimitsApi;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::view::minijinja::{self, Value};

use crate::actions::RenderScript;
use crate::{PlausibleApi, PlausibleConfig, PlausibleManager};

/// Registers the package: its config, the `plausible::components.script` view and the
/// `plausible_script()` template function, the `plausible:health` command and the API.
///
/// The rate limits (on by default) run on `HttpClientRateLimitsServiceProvider`: register it
/// too, or boot fails naming the throttled surfaces.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlausibleServiceProvider;

impl ServiceProvider for PlausibleServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.views()
            .namespace(crate::NAMESPACE, laravel::embed!("resources/views"))
            .minijinja(|environment| {
                environment.add_function("plausible_script", plausible_script);
            });
        app.discover(env!("CARGO_CRATE_NAME"));
        app.instance_as(Arc::new(PlausibleManager) as Arc<dyn PlausibleApi>);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config().section::<PlausibleConfig>().clone();
        if config.time_zone().is_none() {
            return Err(laravel::Error::msg(format!(
                "APP_TIMEZONE must name an IANA time zone such as UTC or Europe/Bratislava, got [{}]",
                config.app_timezone.trim()
            )));
        }
        let throttled = config.throttled_surfaces();
        if !throttled.is_empty() && app.resolve::<dyn RateLimitsApi>().await.is_err() {
            return Err(laravel::Error::msg(format!(
                "plausible rate limits ({}) need HttpClientRateLimitsServiceProvider: register it, or turn the limits \
                 off (PLAUSIBLE_<SURFACE>_RATELIMIT_ENABLED=false)",
                throttled.join(", ")
            )));
        }
        Ok(())
    }
}

// `{{ plausible_script() }}` / `{{ plausible_script("docs.example.com") }}`: the PHP twin's
// `@plausibleScript` directive and `<x-plausible-script>` component.
fn plausible_script(domain: Option<&str>) -> Result<Value, minijinja::Error> {
    // The fake renders the real tag too, so the action is the whole story.
    RenderScript
        .execute(domain)
        .map(Value::from_safe_string)
        .map_err(|error| minijinja::Error::new(minijinja::ErrorKind::InvalidOperation, error.to_string()))
}
