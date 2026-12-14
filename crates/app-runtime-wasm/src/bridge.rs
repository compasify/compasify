use crate::{Answer, Call, Fault, Request, wit::compasify::app::database as w};
use integration_sdk::app_database::DatabaseError;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use wasmtime::{StoreLimits, StoreLimitsBuilder};

const MAX_DB_CALLS: u8 = 24;
const CALL_LIMIT: Duration = Duration::from_millis(500);

pub(crate) fn limits() -> StoreLimits {
    StoreLimitsBuilder::new()
        .memory_size(16 * 1024 * 1024)
        .memories(1)
        .tables(4)
        .instances(8)
        .table_elements(4096)
        .trap_on_grow_failure(true)
        .build()
}

pub(crate) struct State {
    pub(crate) limits: StoreLimits,
    pub(crate) failure: Option<Fault>,
    sender: mpsc::Sender<Request>,
    deadline: Instant,
    tx: Option<u64>,
    remaining: u8,
    active: bool,
}

impl State {
    pub(crate) fn new(sender: mpsc::Sender<Request>, deadline: Instant) -> Self {
        Self {
            limits: limits(),
            failure: None,
            sender,
            deadline,
            tx: None,
            remaining: MAX_DB_CALLS,
            // No authority during component instantiation.
            active: false,
        }
    }

    pub(crate) fn activate(&mut self) {
        self.active = true;
    }

    pub(crate) fn finish(&self) -> Result<(), Fault> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if self.tx.is_some() {
            return Err(Fault::Database(DatabaseError::TransactionAborted));
        }
        if Instant::now() >= self.deadline {
            return Err(Fault::Timeout);
        }
        Ok(())
    }

    fn failed<T>(&mut self, error: DatabaseError) -> Result<T, w::DbError> {
        let fault = match error {
            DatabaseError::Timeout => Fault::Timeout,
            DatabaseError::LimitExceeded => Fault::Limit,
            _ => Fault::Database(error),
        };
        self.failure.get_or_insert(fault);
        Err(error.into())
    }

    fn invalid<T>(&mut self) -> Result<T, w::DbError> {
        self.failed(DatabaseError::TransactionAborted)
    }

    fn exchange(&mut self, call: Call) -> Result<Answer, w::DbError> {
        if !self.active || self.failure.is_some() {
            return self.invalid();
        }
        if self.remaining == 0 {
            return self.failed(DatabaseError::LimitExceeded);
        }
        self.remaining -= 1;
        let matching = match &call {
            Call::Begin(_) => self.tx.is_none(),
            Call::Commit(id) | Call::Rollback(id) => self.tx == Some(*id),
            Call::Query(tx, _) | Call::Mutate(tx, _) | Call::Bulk(tx, _) => self.tx == *tx,
        };
        if !matching {
            return self.invalid();
        }
        let end = self.deadline.min(Instant::now() + CALL_LIMIT);
        if Instant::now() >= end {
            return self.failed(DatabaseError::Timeout);
        }
        let (reply, mut response) = oneshot::channel();
        if self.sender.try_send(Request { call, reply }).is_err() {
            return self.invalid();
        }
        // This code runs only on the Wasm blocking worker, never on the DB
        // executor. An epoch alone cannot interrupt synchronous host I/O.
        loop {
            if Instant::now() >= end {
                return self.failed(DatabaseError::Timeout);
            }
            match response.try_recv() {
                Ok(Ok(answer)) => return Ok(answer),
                Ok(Err(e)) => return self.failed(e),
                Err(oneshot::error::TryRecvError::Closed) => return self.invalid(),
                Err(oneshot::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }
}

impl w::Host for State {
    fn query(&mut self, tx: Option<u64>, request: w::QueryRequest) -> Result<w::Page, w::DbError> {
        match self.exchange(Call::Query(tx, request.into()))? {
            Answer::Page(page) => Ok(page.into()),
            _ => self.invalid(),
        }
    }
    fn mutate(&mut self, tx: Option<u64>, command: w::Mutation) -> Result<w::WriteResult, w::DbError> {
        match self.exchange(Call::Mutate(tx, command.into()))? {
            Answer::Write(result) => Ok(result.into()),
            _ => self.invalid(),
        }
    }
    fn bulk(&mut self, tx: Option<u64>, command: w::Batch) -> Result<Vec<w::WriteResult>, w::DbError> {
        match self.exchange(Call::Bulk(tx, command.into()))? {
            Answer::Batch(results) => Ok(results.into_iter().map(Into::into).collect()),
            _ => self.invalid(),
        }
    }
    fn begin(&mut self, operation_key: String) -> Result<u64, w::DbError> {
        match self.exchange(Call::Begin(operation_key))? {
            Answer::Handle(handle) => {
                self.tx = Some(handle);
                Ok(handle)
            }
            _ => self.invalid(),
        }
    }
    fn commit(&mut self, tx: u64) -> Result<(), w::DbError> {
        match self.exchange(Call::Commit(tx))? {
            Answer::Done => {
                self.tx = None;
                Ok(())
            }
            _ => self.invalid(),
        }
    }
    fn rollback(&mut self, tx: u64) -> Result<(), w::DbError> {
        match self.exchange(Call::Rollback(tx))? {
            Answer::Done => {
                self.tx = None;
                self.failure = Some(Fault::Database(DatabaseError::TransactionAborted));
                Ok(())
            }
            _ => self.invalid(),
        }
    }
}
