//! What ends a request that is under way: Esc or "stop" ends everything, and a newer request ends the one before it, as
//! in the app. What an ended request has not yet done, it does not do.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

type Say = dyn Fn(&str, &str) + Send + Sync;

/// Follows a model's answer as it is written: the id of its card, and the words that came.
#[derive(Clone)]
pub struct Words(Arc<Say>);

impl Words {
    pub fn say(&self, card: &str, more: &str) {
        (self.0)(card, more);
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        out.write_str("Words")
    }
}

#[derive(Debug, Default)]
struct Counts {
    stops: AtomicU64,
    requests: AtomicU64,
}

/// The user's stops and requests, shared by the app.
#[derive(Debug, Clone, Default)]
pub struct Stops(Arc<Counts>);

impl Stops {
    /// Esc or "stop": ends everything under way.
    pub fn stop(&self) {
        self.0.stops.fetch_add(1, Ordering::SeqCst);
    }

    /// A new request, which ends the one before it.
    pub fn request(&self) -> Ticket {
        let request = self.0.requests.fetch_add(1, Ordering::SeqCst) + 1;
        Ticket {
            request: Some(request),
            ..self.confirmed()
        }
    }

    /// What only a stop ends: a yes to a question, or the Studio's "New capture".
    pub fn confirmed(&self) -> Ticket {
        Ticket {
            stops: self.clone(),
            at: self.0.stops.load(Ordering::SeqCst),
            request: None,
            cancelled: Arc::default(),
            words: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ticket {
    stops: Stops,
    at: u64,
    request: Option<u64>,
    /// The user cancelled this one (the card's Cancel while its yes runs).
    cancelled: Arc<AtomicBool>,
    /// Who follows the answer of a model as it is written: a voice says it as it comes.
    words: Option<Words>,
}

impl Ticket {
    /// The request with `words` told the model's answer as it is written.
    pub fn followed(mut self, words: impl Fn(&str, &str) + Send + Sync + 'static) -> Self {
        self.words = Some(Words(Arc::new(words)));
        self
    }

    pub fn words(&self) -> Option<&Words> {
        self.words.as_ref()
    }

    /// Whether it was ended: nothing more is done for it.
    pub fn ended(&self) -> bool {
        let counts = &self.stops.0;
        self.cancelled.load(Ordering::SeqCst)
            || counts.stops.load(Ordering::SeqCst) != self.at
            || self
                .request
                .is_some_and(|request| counts.requests.load(Ordering::SeqCst) != request)
    }

    /// The number of the request among the requests; 0 for a yes, which is none.
    pub fn number(&self) -> u64 {
        self.request.unwrap_or_default()
    }

    /// Ends this one alone.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// The number of the latest request: whether one was asked since a yes was asked for.
    pub(super) fn latest_request(&self) -> u64 {
        self.stops.0.requests.load(Ordering::SeqCst)
    }

    /// Ends everything, as the "stop" command does.
    pub fn stop_all(&self) {
        self.stops.stop();
    }
}
