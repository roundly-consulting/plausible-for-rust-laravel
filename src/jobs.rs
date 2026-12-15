//! The queued capture.

use laravel::queue::{Queueable, job};

use crate::actions::CaptureEvent;
use crate::data::{CaptureEventRequest, Visitor};

/// Captures one event on a queue worker, as the visitor captured when it was dispatched (the
/// user agent and IP address travel with the job; nothing else of the request does). A job of
/// a cancelled batch is skipped by the worker.
///
/// Like the PHP twin's job, it sends through the real client, never a swapped-in fake; while a
/// [`PlausibleFake`](crate::PlausibleFake) is bound it sends nothing, as the PHP fake's faked
/// HTTP client keeps its jobs offline. It waits for the `events` budget in the worker (an exhausted max wait fails the attempt with
/// [`PlausibleError::RateLimitExceeded`](crate::PlausibleError::RateLimitExceeded), which the
/// queue retries).
#[derive(Debug, Clone, Queueable)]
pub struct CaptureEventJob {
    /// The event.
    pub request: CaptureEventRequest,
    /// The visitor's user agent.
    pub user_agent: String,
    /// The visitor's IP address.
    pub ip_address: String,
}

impl CaptureEventJob {
    /// The job for `request`, as `visitor`.
    pub fn new(request: CaptureEventRequest, visitor: Visitor) -> Self {
        Self {
            request,
            user_agent: visitor.user_agent,
            ip_address: visitor.ip_address,
        }
    }
}

#[job(name = "plausible.capture")]
impl CaptureEventJob {
    async fn handle(self) -> laravel::Result<()> {
        if crate::plausible().await.is_ok_and(|api| api.is_offline()) {
            return Ok(());
        }
        let visitor = Visitor::new(self.user_agent, self.ip_address);
        CaptureEvent.execute(Some(&visitor), &self.request).await?;
        Ok(())
    }
}
