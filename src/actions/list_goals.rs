use crate::PlausibleError;
use crate::data::GoalResult;
use crate::transport;

/// `GET /api/v1/sites/goals`: every goal of a site, following `meta.after` page by page.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListGoals;

impl ListGoals {
    /// The goals.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self, site: &str) -> Result<Vec<GoalResult>, PlausibleError> {
        let query = vec![("site_id".to_owned(), site.to_owned())];
        let rows = transport::paginate("/api/v1/sites/goals", "goals", Some(site), query).await?;
        Ok(rows.into_iter().map(GoalResult::from_json).collect())
    }
}
