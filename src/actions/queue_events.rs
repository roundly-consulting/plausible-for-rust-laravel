use laravel::queue::{self, BatchId};

use crate::PlausibleError;
use crate::data::{CaptureEventRequest, Visitor};
use crate::jobs::CaptureEventJob;

/// Dispatches many captures as one batch named `plausible:capture`; a cancelled batch skips its
/// remaining captures.
#[derive(Debug, Clone, Copy, Default)]
pub struct QueueEvents;

impl QueueEvents {
    /// The batch's id.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and a queue failure.
    pub async fn execute(
        &self,
        visitor: Option<&Visitor>,
        requests: Vec<CaptureEventRequest>,
    ) -> Result<BatchId, PlausibleError> {
        let visitor = visitor.ok_or(PlausibleError::VisitorRequired)?;
        let jobs: Vec<CaptureEventJob> = requests
            .into_iter()
            .map(|request| CaptureEventJob::new(request, visitor.clone()))
            .collect();
        queue::batch(jobs)
            .name("plausible:capture")
            .await
            .map_err(PlausibleError::framework)
    }
}
