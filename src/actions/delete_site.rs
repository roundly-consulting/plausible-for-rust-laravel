use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::transport::{self, Auth, Call};

/// `DELETE /api/v1/sites/{site}`: deletes a site and all its stats.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteSite;

impl DeleteSite {
    /// `false` only when Plausible answers `"deleted": false`.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, site: &str) -> Result<bool, PlausibleError> {
        let path = format!("/api/v1/sites/{}", crate::php::segment(site));
        let call = Call::new(Surface::Sites, Method::DELETE, path, Auth::Token).site(site);
        Ok(transport::send(call).await?.json_key("deleted") != serde_json::Value::Bool(false))
    }
}
