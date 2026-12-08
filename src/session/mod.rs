//! Local session persistence: identifiers, metadata records, repository, and event logs.

pub mod event_writer;
pub mod id;
pub mod record;
pub mod repository;

pub use event_writer::EventWriter;
pub use id::SessionId;
pub use record::{SessionRecord, SessionState};
pub use repository::SessionRepository;
