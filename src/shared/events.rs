use std::time::{Duration, SystemTime};

use axum::response::sse::{Event, KeepAlive, Sse};
use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::{sync::broadcast, time::Instant};
use tokio_stream::{
    Stream, StreamExt,
    wrappers::{BroadcastStream, errors::BroadcastStreamRecvError},
};
use uuid::Uuid;

/// Events a slow stream may fall behind by before it is told to resync.
const CAPACITY: usize = 256;
/// Proxies drop idle connections; a comment frame this often keeps them open.
const KEEP_ALIVE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderEventKind {
    Placed,
    StatusChanged,
}

/// Something that happened to an order, sent to the streams allowed to see
/// it. Who owns the order travels with the event for filtering but is never
/// sent.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OrderEvent {
    #[serde(skip)]
    pub kind: OrderEventKind,
    pub order_id: Uuid,
    pub status: String,
    pub delivery_name: String,
    pub at: DateTime<Utc>,
    #[serde(skip)]
    pub user_id: Uuid,
    #[serde(skip)]
    pub from_demo: bool,
}

impl OrderEvent {
    /// The SSE `event:` name.
    fn name(&self) -> &'static str {
        match self.kind {
            OrderEventKind::Placed => "order_placed",
            OrderEventKind::StatusChanged => "status_changed",
        }
    }
}

/// In-process fan-out of order events to open streams. Single instance only:
/// with several API instances each would hear only its own writes.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<OrderEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        Self { sender }
    }

    /// Sends to every open stream. Nobody listening is normal, not an error.
    pub fn publish(&self, event: OrderEvent) {
        let _no_listeners_is_fine = self.sender.send(event);
    }

    /// An SSE response of the events `keep` lets through, ending at `until`
    /// (the token's expiry: a stream never outlives the token that opened
    /// it). A stream that falls more than `CAPACITY` events behind gets one
    /// `resync` event, telling the client to refetch.
    pub fn stream<F>(
        &self,
        until: SystemTime,
        keep: F,
    ) -> Sse<impl Stream<Item = Result<Event, axum::Error>> + use<F>>
    where
        F: Fn(&OrderEvent) -> bool + Send + 'static,
    {
        let events =
            BroadcastStream::new(self.sender.subscribe()).filter_map(
                move |received| match received {
                    Ok(event) if keep(&event) => {
                        Some(Event::default().event(event.name()).json_data(&event))
                    }
                    Ok(_) => None,
                    Err(BroadcastStreamRecvError::Lagged(_)) => {
                        Some(Ok(Event::default().event("resync").data("{}")))
                    }
                },
            );
        // `end` yields one `None` at the deadline, where `map_while` stops the
        // stream; an `until` already past ends it at once.
        let deadline = Instant::now()
            + until
                .duration_since(SystemTime::now())
                .unwrap_or(Duration::ZERO);
        let end = tokio_stream::once(())
            .then(move |()| tokio::time::sleep_until(deadline))
            .map(|()| None);
        let events = events.map(Some).merge(end).map_while(|event| event);
        Sse::new(events).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
