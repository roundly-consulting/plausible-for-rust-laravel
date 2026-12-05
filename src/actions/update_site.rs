use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{SiteResult, UpdateSiteRequest};
use crate::transport::{self, Auth, Call};

/// `PUT /api/v1/sites/{site}`: moves a site to a new domain.
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdateSite;

impl UpdateSite {
    /// The updated site.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, request: &UpdateSiteRequest) -> Result<SiteResult, PlausibleError> {
        let path = format!("/api/v1/sites/{}", crate::php::segment(&request.site));
        let call = Call::new(Surface::Sites, Method::PUT, path, Auth::Token)
            .site(request.site.clone())
            .body(request.to_body());
        Ok(SiteResult::from_response(&transport::send(call).await?))
    }
}
