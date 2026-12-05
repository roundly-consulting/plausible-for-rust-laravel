use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{ApiResponse, CaptureEventRequest, Visitor};
use crate::transport::{self, Auth, Call};

/// `POST /api/event`: one pageview or custom event, as `visitor` (its user agent and IP address
/// go out as `User-Agent` and `X-Forwarded-For`; the API key never does).
#[derive(Debug, Clone, Copy, Default)]
pub struct CaptureEvent;

impl CaptureEvent {
    /// Plausible's answer (`202 Accepted`).
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and every Events API failure.
    pub async fn execute(
        &self,
        visitor: Option<&Visitor>,
        request: &CaptureEventRequest,
    ) -> Result<ApiResponse, PlausibleError> {
        let visitor = visitor.ok_or(PlausibleError::VisitorRequired)?;
        let call = Call::new(
            Surface::Events,
            Method::POST,
            "/api/event",
            Auth::Visitor(visitor.clone()),
        )
        .site(request.site.clone())
        .body(request.to_body());
        transport::send(call).await
    }
}
