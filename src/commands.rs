//! `plausible:health`.

use laravel::console::{Console, command};

use crate::plausible;

/// Reports whether the URL and key are set, whether Plausible answers, and whether it accepts
/// the key. `--site` checks the key against that site's Stats API (default: `PLAUSIBLE_SITE`,
/// else the Sites API). Exits 1 when anything is wrong.
#[command("plausible:health")]
pub async fn health(
    /// Verify the API key against this site's Stats API (defaults to the configured site)
    #[arg(long)]
    site: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let site = site.filter(|site| !site.is_empty());
    let health = plausible().await?.health(site.as_deref()).await;
    let yes_no = |value: bool| if value { "yes" } else { "no" };
    console.line("Plausible health check");
    console.line(format!("  URL configured: {}", yes_no(health.has_url)));
    console.line(format!("  Key configured: {}", yes_no(health.has_key)));
    console.line(format!("  Reachable:      {}", yes_no(health.reachable)));
    console.line(format!("  Key accepted:   {}", yes_no(health.authorized)));
    if let Some(status) = health.status {
        console.line(format!("  HTTP status:    {status}"));
    }
    if health.ok() {
        console.info(&health.message);
        return Ok(0);
    }
    console.error(&health.message);
    Ok(1)
}
