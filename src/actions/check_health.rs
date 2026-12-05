use crate::config::PlausibleConfig;
use crate::data::HealthResult;
use crate::transport;

/// Checks the configuration and the API key with one probe: the realtime visitors of a site
/// (Stats API), or the first site (Sites API) when no site is known. The probe is never rate
/// limited or retried.
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckHealth;

impl CheckHealth {
    /// The verdict, with the PHP twin's messages.
    pub async fn execute(&self, site: Option<&str>) -> HealthResult {
        let config = PlausibleConfig::current();
        let has_url = config.url().is_some();
        let has_key = config.key().is_some();
        if !has_url || !has_key {
            return HealthResult {
                has_url,
                has_key,
                reachable: false,
                authorized: false,
                status: None,
                message: "Plausible is not fully configured. Set PLAUSIBLE_URL and PLAUSIBLE_API_KEY (the key is needed for the Stats and Sites APIs; event capture works without it).".to_owned(),
            };
        }
        let site = site.map(str::to_owned).or_else(|| config.site().map(str::to_owned));
        let (path, query) = match &site {
            Some(site) => (
                "/api/v1/stats/realtime/visitors",
                vec![("site_id".to_owned(), site.clone())],
            ),
            None => ("/api/v1/sites", vec![("limit".to_owned(), "1".to_owned())]),
        };
        let status = match transport::probe(&config, path, &query).await {
            Ok(status) => status,
            Err(error) => {
                return verdict(false, false, None, format!("Could not reach Plausible: {error}"));
            }
        };
        let message = |text: String| verdict(true, false, Some(status), text);
        match status {
            200..=299 => verdict(
                true,
                true,
                Some(status),
                match &site {
                    Some(site) => format!("Plausible is reachable and the API key can read stats for {site}."),
                    None => "Plausible is reachable and the API key is accepted by the Sites API.".to_owned(),
                },
            ),
            500.. => verdict(false, false, Some(status), format!("Plausible answered with a server error (HTTP {status}).")),
            404 => verdict(
                false,
                false,
                Some(status),
                "Plausible API endpoint not found (HTTP 404). Check that PLAUSIBLE_URL points at your Plausible instance.".to_owned(),
            ),
            429 => message("Plausible is rate-limiting this API key (HTTP 429), so it could not be verified. Retry later.".to_owned()),
            401..=403 => message(match &site {
                Some(site) => format!(
                    "Plausible rejected the API key for {site} (HTTP {status}). Check the key, and that the key's team owns the site."
                ),
                None => format!(
                    "The API key cannot use the Sites API (HTTP {status}). Stats API keys are refused there, and the Sites API needs a Sites API key (an Enterprise feature). Set PLAUSIBLE_SITE, or run `plausible:health --site=<domain>`, to verify a Stats API key against the Stats API instead."
                ),
            }),
            _ => message(format!("Plausible refused the health probe (HTTP {status}).")),
        }
    }
}

fn verdict(reachable: bool, authorized: bool, status: Option<u16>, message: String) -> HealthResult {
    HealthResult {
        has_url: true,
        has_key: true,
        reachable,
        authorized,
        status,
        message,
    }
}
