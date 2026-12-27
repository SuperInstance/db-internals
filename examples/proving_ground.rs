//! Proving-ground harness for `db-internals`: runs the README quick-start workload
//! 10 times, asserting its checks every iteration, and prints a deterministic
//! iteration count plus measured wall time. Same count on every machine;
//! elapsed time is the measured part. See docs/THOR-PROVING-GROUND.md.
#![allow(unused_variables, unused_mut)]

use db_internals::*;

fn main() {
    let iterations: u64 = 10;
    let start = std::time::Instant::now();
    let mut count_checksum: u64 = 0;
    for i in 0..iterations {
        count_checksum += i + 1;
        // Create a table
        let users = Relation::with_tuples(
            vec!["id".into(), "name".into(), "age".into()],
            vec![
                Tuple::new(vec![
                    Value::Int(1),
                    Value::Text("Alice".into()),
                    Value::Int(30),
                ]),
                Tuple::new(vec![
                    Value::Int(2),
                    Value::Text("Bob".into()),
                    Value::Int(25),
                ]),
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
        let schedule = Schedule::new(vec![Operation::read(1, "x"), Operation::write(2, "x")]);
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
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "proving_ground crate=db-internals iterations={iterations} count_checksum={count_checksum} elapsed_ms={elapsed_ms:.3}"
    );
}
