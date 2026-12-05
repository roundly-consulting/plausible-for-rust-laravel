use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::GoalId;
use crate::transport::{self, Auth, Call};

/// `DELETE /api/v1/sites/goals/{goal}`: deletes a goal of a site.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteGoal;

impl DeleteGoal {
    /// `false` only when Plausible answers `"deleted": false`.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, site: &str, goal: &GoalId) -> Result<bool, PlausibleError> {
        let path = format!("/api/v1/sites/goals/{}", crate::php::segment(&goal.to_string()));
        let call = Call::new(Surface::Sites, Method::DELETE, path, Auth::Token)
            .site(site)
            .body(serde_json::json!({"site_id": site}));
        Ok(transport::send(call).await?.json_key("deleted") != serde_json::Value::Bool(false))
    }
}
