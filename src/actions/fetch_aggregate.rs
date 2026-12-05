use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{AggregateRequest, ApiResponse};
use crate::transport::{self, Auth, Call};

/// `GET /api/v1/stats/aggregate`: metric totals over a period.
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchAggregate;

impl FetchAggregate {
    /// The raw response (parse it with the result type's `from_response`).
    ///
    /// # Errors
    ///
    /// An invalid request (such as the `all` period) and every Stats API failure.
    pub async fn execute(&self, request: &AggregateRequest) -> Result<ApiResponse, PlausibleError> {
        let query = request.to_query()?;
        let call = Call::new(Surface::Stats, Method::GET, "/api/v1/stats/aggregate", Auth::Token)
            .site(request.site.clone())
            .query(query);
        transport::send(call).await
    }
}
