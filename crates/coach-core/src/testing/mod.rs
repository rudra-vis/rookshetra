//! Contract suites: generic checks every implementation of a port must pass.
//! Adapter crates call these from their own tests (feature `testing`).

// Contract suites are test code: failing loudly with expect() is their job.
#![allow(clippy::expect_used)]

mod engine;
mod llm;
pub mod oracle;
mod source;
mod store;
mod tablebase;

pub use engine::engine_contract;
pub use llm::llm_contract;
pub use source::source_contract;
pub use store::store_contract;
pub use tablebase::{TABLEBASE_CASES, tablebase_contract};
