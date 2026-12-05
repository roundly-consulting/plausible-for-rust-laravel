use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{QueryRequest, QueryResult};
use crate::transport::{self, Auth, Call};

/// `POST /api/v2/query`: a Stats API v2 query.
#[derive(Debug, Clone, Copy, Default)]
pub struct RunQuery;

impl RunQuery {
    /// The query's rows.
    ///
    /// # Errors
    ///
    /// Every Stats API failure.
    pub async fn execute(&self, request: &QueryRequest) -> Result<QueryResult, PlausibleError> {
        let call = Call::new(Surface::Stats, Method::POST, "/api/v2/query", Auth::Token)
            .site(request.site.clone())
            .body(request.to_body());
        Ok(QueryResult::from_response(transport::send(call).await?))
    }
}
