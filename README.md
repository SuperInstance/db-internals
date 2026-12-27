# db-internals

**Learn database internals by reading Rust.**

B-trees. Write-ahead logging. ARIES recovery. Two-phase locking. Query optimization. All the stuff inside every database, implemented in clean Rust you can actually read.

Zero unsafe code. Repairs are checked against brute force on small random inputs.

---

## What's inside

| Module | What it does |
|---|---|
| `relational` | Relations, tuples, and the full relational algebra — select, project, join, union, difference, rename |
| `btree` | B-tree with insert, search, range queries, and node splitting |
| `hash_index` | Chained hash table (separate chaining) and extendible hash table (dynamic hashing) |
| `query_opt` | Query optimizer with cost estimation, selection pushdown, and DP-based join ordering |
| `transactions` | ACID transaction schedules, conflict detection, precedence graphs, conflict serializability |
| `concurrency` | Two-phase locking (2PL) with shared/exclusive locks, lock upgrade (no deadlock detection) |
| `recovery` | Write-ahead logging (WAL), ARIES-style redo/undo recovery, checkpoints, CLRs |
| `normal_forms` | Functional dependencies, attribute closure, 1NF/2NF/3NF/BCNF, BCNF and 3NF decomposition (up to 20 attributes) |

---

## Install

```toml
[dependencies]
db-internals = "0.1.1"
```

---

## Build a mini database in 20 lines

```rust
use db_internals::*;

// Create a table
let users = Relation::with_tuples(
    vec!["id".into(), "name".into(), "age".into()],
    vec![
        Tuple::new(vec![Value::Int(1), Value::Text("Alice".into()), Value::Int(30)]),
        Tuple::new(vec![Value::Int(2), Value::Text("Bob".into()), Value::Int(25)]),
    ],
);

// Query it: find everyone aged 30
let results = users.select(|t, schema| {
    let idx = schema.iter().position(|s| s == "age").unwrap();
    t.values[idx] == Value::Int(30)
});
assert_eq!(results.cardinality(), 1);

// Index it with a B-tree
let mut index = BTree::with_order(4);
index.insert(1, b"Alice".to_vec());
index.insert(2, b"Bob".to_vec());
assert_eq!(index.search(1), Some(&b"Alice".to_vec()));

// Run transactions and check serializability
let schedule = Schedule::new(vec![
    Operation::read(1, "x"),
    Operation::write(2, "x"),
]);
assert!(!schedule.precedence_graph().has_cycle());

// Log writes for crash recovery
let mut wal = WAL::new();
wal.begin(1);
wal.update(1, 0, 0, b"old".to_vec(), b"new".to_vec());
wal.commit(1);
let analysis = wal.analyze();
let mut pages = std::collections::HashMap::new();
wal.redo(&analysis, &mut pages);
wal.undo(&analysis, &mut pages);
assert_eq!(pages[&0], b"new");
```

That's a table, an index, a transaction schedule, and a write-ahead log. This is what databases do.

---

## How it works

**Relational algebra** — The five fundamental operations (σ, π, ⋈, ∪, −) are complete: any SQL query is a composition of these.

**B-tree** — Balanced tree where every leaf is at the same depth. O(log n) search, insert, and range queries. Nodes split when full.

**Hash indexes** — Chained hashing for simplicity. Extendible hashing for auto-resizing with O(1) average lookup.

**Query optimizer** — Estimates plan costs using statistics, then uses dynamic programming to find the cheapest tree of hash joins (up to 16 relations) under that estimate. The estimate is a toy: it knows nothing about join keys. Selection pushdown moves a filter below a join only when every column in it is written `relation.column`.

**ACID & serializability** — Builds a precedence graph from a transaction schedule. If it's acyclic, the schedule is conflict serializable. View serializability is tested by trying serial orders, so for more than 8 transactions it may return no answer.

**Two-phase locking** — Growing phase (acquire locks) → shrinking phase (release locks). Guarantees serializability. Can deadlock.

**ARIES recovery** — Analysis → Redo → Undo. Replays history, then rolls back uncommitted transactions. It reads the whole log, because a checkpoint here records no dirty page table. Undo assumes strict two-phase locking. The WAL rule (log before data) is described, not simulated against a disk.

**Normal forms** — Functional dependencies → attribute closure → candidate keys → decomposition. BCNF decomposition is lossless but may lose dependencies; 3NF keeps them. Attribute subsets are enumerated, so the limit is 20 attributes: above it the checks return false and the decompositions return nothing.

---

## Version history

- **0.1.1**: fixes wrong results in recovery, BCNF decomposition, join ordering, selection pushdown, view serializability and the extendible hash table. See CHANGELOG.md.
- **0.1.0**: first release. See crates.io.

---

## Example

See [`examples/basic.rs`](examples/basic.rs) for the smallest working use:

```sh
cargo run --example basic
```

## Links

- API docs: https://docs.rs/db-internals
- crates.io: https://crates.io/crates/db-internals

## License

MIT
