use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{ApiResponse, BreakdownRequest};
use crate::transport::{self, Auth, Call};

/// `GET /api/v1/stats/breakdown`: metrics per property value, one page.
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchBreakdown;

impl FetchBreakdown {
    /// The raw response (parse it with the result type's `from_response`).
    ///
    /// # Errors
    ///
    /// An invalid request (such as the `all` period) and every Stats API failure.
    pub async fn execute(&self, request: &BreakdownRequest) -> Result<ApiResponse, PlausibleError> {
        let query = request.to_query()?;
        let call = Call::new(Surface::Stats, Method::GET, "/api/v1/stats/breakdown", Auth::Token)
            .site(request.site.clone())
            .query(query);
        transport::send(call).await
    }
}
