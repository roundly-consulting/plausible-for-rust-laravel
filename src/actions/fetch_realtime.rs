use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::transport::{self, Auth, Call};

/// `GET /api/v1/stats/realtime/visitors`: the visitors on a site in the last five minutes,
/// read as PHP's `(int)` cast reads the body.
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchRealtime;

impl FetchRealtime {
    /// The current visitors of `site`.
    ///
    /// # Errors
    ///
    /// As every Stats API call (see [`PlausibleError`]).
    pub async fn execute(&self, site: &str) -> Result<i64, PlausibleError> {
        let call = Call::new(
            Surface::Stats,
            Method::GET,
            "/api/v1/stats/realtime/visitors",
            Auth::Token,
        )
        .site(site)
        .query(vec![("site_id".to_owned(), site.to_owned())]);
        let response = transport::send(call).await?;
        Ok(crate::php::int_cast(&response.text()))
    }
}
