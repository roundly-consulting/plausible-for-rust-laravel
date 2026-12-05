use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::SiteResult;
use crate::transport::{self, Auth, Call};

/// `GET /api/v1/sites/{site}`: one site.
#[derive(Debug, Clone, Copy, Default)]
pub struct GetSite;

impl GetSite {
    /// The site.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, site: &str) -> Result<SiteResult, PlausibleError> {
        let path = format!("/api/v1/sites/{}", crate::php::segment(site));
        let call = Call::new(Surface::Sites, Method::GET, path, Auth::Token).site(site);
        Ok(SiteResult::from_response(&transport::send(call).await?))
    }
}
