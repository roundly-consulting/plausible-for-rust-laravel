use crate::PlausibleError;
use crate::data::{CaptureEventRequest, Visitor};
use crate::jobs::CaptureEventJob;

/// Dispatches one capture onto the queue, with the visitor captured now: the job carries the
/// user agent and IP address, as the PHP twin's `CaptureEventJob` does.
#[derive(Debug, Clone, Copy, Default)]
pub struct QueueEvent;

impl QueueEvent {
    /// Dispatches the job.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::VisitorRequired`] without a visitor, and a queue failure.
    pub async fn execute(&self, visitor: Option<&Visitor>, request: CaptureEventRequest) -> Result<(), PlausibleError> {
        let visitor = visitor.ok_or(PlausibleError::VisitorRequired)?;
        CaptureEventJob::new(request, visitor.clone())
            .dispatch()
            .await
            .map_err(PlausibleError::framework)?;
        Ok(())
    }
}
