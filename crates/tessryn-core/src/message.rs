use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};

/// A queued message: the handler it is for and its payload.
pub(crate) type Envelope = (u64, Box<dyn Any + Send>);

/// Sends typed messages to a node's handler on the UI owner, from any thread.
///
/// Messages wait in a bounded queue until the next frame. A message whose node has been
/// unmounted is dropped and counted, never delivered (PRD §6.2).
pub struct Sender<M> {
    pub(crate) tx: SyncSender<Envelope>,
    pub(crate) handler: u64,
    pub(crate) queued: Arc<AtomicUsize>,
    pub(crate) _message: PhantomData<fn(M)>,
}

impl<M> Clone for Sender<M> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            handler: self.handler,
            queued: self.queued.clone(),
            _message: PhantomData,
        }
    }
}

impl<M> fmt::Debug for Sender<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender")
            .field("handler", &self.handler)
            .finish()
    }
}

/// Why a message wasn't queued. The message is handed back.
#[derive(Debug, PartialEq, Eq)]
pub enum SendError<M> {
    /// The queue is at capacity. Try again after the next frame.
    Full(M),
    /// The composer is gone.
    Closed(M),
}

impl<M: Send + 'static> Sender<M> {
    /// Queues a message without blocking.
    pub fn try_send(&self, message: M) -> Result<(), SendError<M>> {
        // Count first, so a frame racing with this send never sees the queue as empty.
        self.queued.fetch_add(1, Ordering::SeqCst);
        match self.tx.try_send((self.handler, Box::new(message))) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.queued.fetch_sub(1, Ordering::SeqCst);
                let (full, (_, payload)) = match e {
                    TrySendError::Full(envelope) => (true, envelope),
                    TrySendError::Disconnected(envelope) => (false, envelope),
                };
                let message = *payload
                    .downcast::<M>()
                    .expect("payload is the sender's message type");
                Err(if full {
                    SendError::Full(message)
                } else {
                    SendError::Closed(message)
                })
            }
        }
    }
}
