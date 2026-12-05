use http::Method;

use crate::PlausibleError;
use crate::config::Surface;
use crate::data::{CreateGoalRequest, GoalResult};
use crate::transport::{self, Auth, Call};

/// `PUT /api/v1/sites/goals`: finds or creates a goal.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateGoal;

impl CreateGoal {
    /// The goal.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, request: &CreateGoalRequest) -> Result<GoalResult, PlausibleError> {
        let call = Call::new(Surface::Sites, Method::PUT, "/api/v1/sites/goals", Auth::Token)
            .site(request.site.clone())
            .body(request.to_body());
        Ok(GoalResult::from_response(&transport::send(call).await?))
    }
}
