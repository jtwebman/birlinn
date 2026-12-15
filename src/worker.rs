//! Optional adapter for blocking providers on targets with native threads.
use crate::{Provider, Service};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::{io, thread};

/// A rejected request never reaches the provider. The caller keeps ownership.
#[derive(Debug, PartialEq, Eq)]
pub enum SubmitError<R> {
    Busy(R),
    Stopped(R),
}

/// A stopped worker may have committed a write before it failed. The caller
/// should reload the underlying state before deciding whether to retry.
#[derive(Debug, PartialEq, Eq)]
pub enum WorkerError<E> {
    Provider(E),
    Stopped,
}

type Reply<S> = Result<<S as Service>::Response, WorkerError<<S as Service>::Error>>;

/// Runs one provider off the UI thread. A single request may be outstanding
/// until its reply is consumed. This bounds both queues and prevents a second
/// submission while the UI is still displaying the previous state.
///
/// Dropping the handle closes the request queue without blocking the caller.
/// An accepted operation runs to completion. The wake callback may still run
/// during shutdown and should only schedule a poll on the application's loop.
pub struct Worker<S: Service> {
    requests: Sender<S::Request>,
    replies: Receiver<Reply<S>>,
    busy: bool,
    stopped: bool,
}

impl<S: Service> Worker<S> {
    /// Calls `wake` on the provider thread after making a reply available.
    /// A provider panic on an unwinding build ends the worker permanently.
    pub fn spawn(
        mut provider: impl Provider<S> + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> io::Result<Self>
    where
        S::Request: Send + 'static,
        S::Response: Send + 'static,
        S::Error: Send + 'static,
    {
        let (requests, incoming) = mpsc::channel();
        let (outgoing, replies) = mpsc::channel();
        thread::Builder::new().spawn(move || {
            for request in incoming {
                let reply = catch_unwind(AssertUnwindSafe(|| provider.handle(request)))
                    .map_err(|_| WorkerError::Stopped)
                    .and_then(|result| result.map_err(WorkerError::Provider));
                let stopped = matches!(reply, Err(WorkerError::Stopped));
                if outgoing.send(reply).is_err() {
                    break;
                }
                wake();
                if stopped {
                    break;
                }
            }
        })?;
        Ok(Self {
            requests,
            replies,
            busy: false,
            stopped: false,
        })
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Submit without waiting. Use [`Self::poll`] to collect the result.
    pub fn submit(&mut self, request: S::Request) -> Result<(), SubmitError<S::Request>> {
        if self.busy {
            return Err(SubmitError::Busy(request));
        }
        if self.stopped {
            return Err(SubmitError::Stopped(request));
        }
        self.requests
            .send(request)
            .map_err(|e| SubmitError::Stopped(e.0))?;
        self.busy = true;
        Ok(())
    }

    /// Take the outstanding reply once, or return `None` without blocking.
    pub fn poll(&mut self) -> Option<Reply<S>> {
        if !self.busy {
            return None;
        }
        let reply = match self.replies.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(WorkerError::Stopped),
        };
        self.busy = false;
        self.stopped = matches!(reply, Err(WorkerError::Stopped));
        Some(reply)
    }
}
