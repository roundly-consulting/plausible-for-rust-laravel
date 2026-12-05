use crate::PlausibleError;
use crate::data::SiteResult;
use crate::transport;

/// `GET /api/v1/sites`: every site the key can manage, following `meta.after` page by page.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListSites;

impl ListSites {
    /// The sites.
    ///
    /// # Errors
    ///
    /// Every Sites API failure.
    pub async fn execute(&self) -> Result<Vec<SiteResult>, PlausibleError> {
        let rows = transport::paginate("/api/v1/sites", "sites", None, Vec::new()).await?;
        Ok(rows.into_iter().map(SiteResult::from_json).collect())
    }
}
