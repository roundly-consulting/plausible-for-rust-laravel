use laravel::view::view;

use crate::PlausibleError;
use crate::config::PlausibleConfig;

/// The tracking-script tag, rendered through the `plausible::components.script` view (a host
/// copy at `resources/views/vendor/plausible/components/script.html` wins). The domain falls
/// back to `PLAUSIBLE_SCRIPT_DOMAIN`, then `PLAUSIBLE_SITE`; with none (or outside an
/// application), the tag is empty.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderScript;

impl RenderScript {
    /// The tag, trimmed.
    ///
    /// # Errors
    ///
    /// When the view can't be rendered.
    pub fn execute(&self, domain: Option<&str>) -> Result<String, PlausibleError> {
        if laravel::context::Context::current().is_none() {
            return Ok(String::new());
        }
        let config = PlausibleConfig::current();
        let domain = match domain {
            Some(domain) => domain.to_owned(),
            None => match config.script_domain().or_else(|| config.site()) {
                Some(domain) => domain.to_owned(),
                None => return Ok(String::new()),
            },
        };
        if domain.is_empty() {
            return Ok(String::new());
        }
        let html = view(
            "plausible::components.script",
            laravel::view::data! { domain => domain, src => config.script_src() },
        )
        .render()
        .map_err(PlausibleError::framework)?;
        Ok(html.into_string().trim().to_owned())
    }
}
