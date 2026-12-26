//! # db-internals
//!
//! Database internals in Rust — B-trees, hash indexes, WAL, ARIES recovery,
//! query optimization, ACID transactions, concurrency control, and normal forms.
//!
//! Learn databases by reading Rust.

pub mod btree;
pub mod concurrency;
pub mod hash_index;
pub mod normal_forms;
pub mod query_opt;
pub mod recovery;
pub mod relational;
pub mod transactions;

pub use btree::BTree;
pub use concurrency::*;
pub use hash_index::{ChainedHashTable, ExtendibleHashTable};
pub use normal_forms::*;
pub use query_opt::QueryOptimizer;
pub use recovery::*;
pub use relational::*;
pub use transactions::*;
