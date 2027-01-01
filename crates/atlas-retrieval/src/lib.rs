//! Atlas memory's retrieval core (`atlas-memory`): one way to key cached
//! embeddings, one vector file that heals, one fusion. It was shared with the
//! code index until ADR-0021 removed that; memory is its only consumer now.

pub mod codec;
mod error;
pub mod rrf;
pub mod vectors;

pub use error::RetrievalError;

#[cfg(test)]
mod tests;
