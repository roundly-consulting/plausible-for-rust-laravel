//! Model events sent to Plausible (the PHP twin's `Trackable` trait).

use laravel::context::Context;
use laravel::event::{Dispatcher, Event};
use laravel::model::{Created, Deleted, Model, ModelKey, Updated};
use serde_json::{Map, Value};

use crate::config::PlausibleConfig;
use crate::data::{CaptureEventRequest, Visitor};
use crate::{PlausibleError, plausible};

/// A model write that sends an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackHook {
    /// After an insert.
    Created,
    /// After an update that changed something.
    Updated,
    /// After a delete.
    Deleted,
    /// After an insert or an update.
    Saved,
}

impl TrackHook {
    fn covers(self, hook: Self) -> bool {
        self == hook || (self == Self::Saved && matches!(hook, Self::Created | Self::Updated))
    }
}

/// Sends a Plausible event when a model is written: list the writes and event names in
/// [`PLAUSIBLE_EVENTS`](Self::PLAUSIBLE_EVENTS), then register the model with [`track`] in a
/// provider's `register` (`plausible_for_rust_laravel::track::<Order>(app.events())`).
///
/// Each event goes out once the surrounding transaction commits (at once outside one): a
/// rolled-back write is never tracked. Nothing is sent without a site. The visitor is the
/// request's (with the [`remember_visitor`](crate::remember_visitor) middleware), else
/// `PLAUSIBLE_TRACKING_USER_AGENT` / `PLAUSIBLE_TRACKING_IP_ADDRESS`. Events are queued unless
/// `PLAUSIBLE_TRACKING_QUEUE=false`.
pub trait Trackable: Model {
    /// The writes to track and their event names: `&[(TrackHook::Created, "Order Placed")]`.
    const PLAUSIBLE_EVENTS: &'static [(TrackHook, &'static str)];

    /// The custom properties sent with `event` (none by default).
    fn plausible_event_props(&self, event: &str) -> Map<String, Value> {
        let _ = event;
        Map::new()
    }

    /// The URL the event is attributed to: `{APP_URL}/{table}/{key}` by default.
    fn plausible_event_url(&self, event: &str) -> String {
        let _ = event;
        let app_url = Context::current().map_or_else(String::new, |_| laravel::config().app.url.clone());
        format!(
            "{}/{}/{}",
            app_url.trim_end_matches('/'),
            Self::META.table,
            Self::META.key.get(self)
        )
    }

    /// The site (default: `PLAUSIBLE_SITE`); `None` sends nothing.
    fn plausible_event_site(&self) -> Option<String> {
        crate::handles::default_site()
    }
}

/// Registers the listeners that send `M`'s [`Trackable::PLAUSIBLE_EVENTS`].
pub fn track<M: Trackable>(events: &mut Dispatcher)
where
    M::Key: ModelKey,
{
    let hooks = M::PLAUSIBLE_EVENTS;
    if hooks.iter().any(|(hook, _)| hook.covers(TrackHook::Created)) {
        events.listen(created::<M>);
    }
    if hooks.iter().any(|(hook, _)| hook.covers(TrackHook::Updated)) {
        events.listen(updated::<M>);
    }
    if hooks.iter().any(|(hook, _)| hook.covers(TrackHook::Deleted)) {
        events.listen(deleted::<M>);
    }
}

async fn created<M: Trackable>(event: Event<Created<M>>) -> laravel::Result<()> {
    send_for(&event.model, TrackHook::Created).await
}

async fn updated<M: Trackable>(event: Event<Updated<M>>) -> laravel::Result<()> {
    send_for(&event.model, TrackHook::Updated).await
}

async fn deleted<M: Trackable>(event: Event<Deleted<M>>) -> laravel::Result<()> {
    send_for(&event.model, TrackHook::Deleted).await
}

async fn send_for<M: Trackable>(model: &M, hook: TrackHook) -> laravel::Result<()> {
    for (listed, name) in M::PLAUSIBLE_EVENTS {
        if listed.covers(hook) {
            dispatch_plausible_event(model, name).await?;
        }
    }
    Ok(())
}

/// Sends event `name` for `model` now (queued unless `PLAUSIBLE_TRACKING_QUEUE=false`).
///
/// # Errors
///
/// A queue or Events API failure. Without a site nothing is sent.
pub async fn dispatch_plausible_event<M: Trackable>(model: &M, name: &str) -> Result<(), PlausibleError> {
    let Some(site) = model.plausible_event_site() else {
        return Ok(());
    };
    let visitor = visitor();
    let mut request = CaptureEventRequest::new(site, model.plausible_event_url(name)).name(name);
    request.props = model.plausible_event_props(name);
    let api = plausible().await.map_err(PlausibleError::framework)?;
    if PlausibleConfig::current().tracking_queue() {
        api.capture_queued(Some(&visitor), request).await
    } else {
        api.capture(Some(&visitor), &request).await.map(|_| ())
    }
}

fn visitor() -> Visitor {
    if let Some(visitor) = crate::middleware::current_visitor()
        && !visitor.user_agent.is_empty()
        && !visitor.ip_address.is_empty()
    {
        return visitor;
    }
    let config = PlausibleConfig::current();
    Visitor::new(config.tracking_user_agent(), config.tracking_ip_address())
}
