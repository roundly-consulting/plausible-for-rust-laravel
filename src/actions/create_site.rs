use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{CreateSiteRequest, SiteResult};
use crate::transport::{self, Auth, Call};

/// `POST /api/v1/sites`: a new site.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateSite;

impl CreateSite {
    /// The site Plausible created.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, request: &CreateSiteRequest) -> Result<SiteResult, PlausibleError> {
        let call = Call::new(Surface::Sites, Method::POST, "/api/v1/sites", Auth::Token)
            .site(request.domain.clone())
            .body(request.to_body());
        Ok(SiteResult::from_response(&transport::send(call).await?))
    }
}
