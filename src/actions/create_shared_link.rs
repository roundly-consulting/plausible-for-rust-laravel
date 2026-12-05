use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{CreateSharedLinkRequest, SharedLinkResult};
use crate::transport::{self, Auth, Call};

/// `PUT /api/v1/sites/shared-links`: finds or creates a shared dashboard link.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateSharedLink;

impl CreateSharedLink {
    /// The link.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, request: &CreateSharedLinkRequest) -> Result<SharedLinkResult, PlausibleError> {
        let call = Call::new(Surface::Sites, Method::PUT, "/api/v1/sites/shared-links", Auth::Token)
            .site(request.site.clone())
            .body(request.to_body());
        Ok(SharedLinkResult::from_response(&transport::send(call).await?))
    }
}
