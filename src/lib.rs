//! # db-internals
//!
//! Database internals in Rust — B-trees, hash indexes, WAL, ARIES recovery,
//! query optimization, ACID transactions, concurrency control, and normal forms.
//!
//! Learn databases by reading Rust.
//!
//! # Example
//!
//! ```
//! //! Basic example for `db-internals`, from the README quick-start (verified as a doctest where the crate includes it).
//! #![allow(unused_variables, unused_mut)]
//!
//! use db_internals::*;
//!
//! fn main() {
//!     // Create a table
//!     let users = Relation::with_tuples(
//!         vec!["id".into(), "name".into(), "age".into()],
//!         vec![
//!             Tuple::new(vec![
//!                 Value::Int(1),
//!                 Value::Text("Alice".into()),
//!                 Value::Int(30),
//!             ]),
//!             Tuple::new(vec![
//!                 Value::Int(2),
//!                 Value::Text("Bob".into()),
//!                 Value::Int(25),
//!             ]),
//!         ],
//!     );
//!
//!     // Query it: find everyone aged 30
//!     let results = users.select(|t, schema| {
//!         let idx = schema.iter().position(|s| s == "age").unwrap();
//!         t.values[idx] == Value::Int(30)
//!     });
//!     assert_eq!(results.cardinality(), 1);
//!
//!     // Index it with a B-tree
//!     let mut index = BTree::with_order(4);
//!     index.insert(1, b"Alice".to_vec());
//!     index.insert(2, b"Bob".to_vec());
//!     assert_eq!(index.search(1), Some(&b"Alice".to_vec()));
//!
//!     // Run transactions and check serializability
//!     let schedule = Schedule::new(vec![Operation::read(1, "x"), Operation::write(2, "x")]);
//!     assert!(!schedule.precedence_graph().has_cycle());
//!
//!     // Log writes for crash recovery
//!     let mut wal = WAL::new();
//!     wal.begin(1);
//!     wal.update(1, 0, 0, b"old".to_vec(), b"new".to_vec());
//!     wal.commit(1);
//!     let analysis = wal.analyze();
//!     let mut pages = std::collections::HashMap::new();
//!     wal.redo(&analysis, &mut pages);
//!     wal.undo(&analysis, &mut pages);
//!     assert_eq!(pages[&0], b"new");
//!     println!("db-internals basic example ok");
//! }
//! ```
//!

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
