use db_internals::query_opt::{PlanNode, RelationStats};
use db_internals::*;
use std::collections::{HashMap, HashSet};

fn recover(wal: &mut WAL) -> HashMap<usize, Vec<u8>> {
    let analysis = wal.analyze();
    let mut pages = HashMap::new();
    wal.redo(&analysis, &mut pages);
    wal.undo(&analysis, &mut pages);
    pages
}

#[test]
fn committed_work_before_a_checkpoint_is_redone() {
    let mut wal = WAL::new();
    wal.begin(1);
    wal.update(1, 0, 0, vec![0], vec![7]);
    wal.commit(1);
    wal.checkpoint(vec![]);
    assert_eq!(recover(&mut wal).get(&0), Some(&vec![7]));
}

#[test]
fn an_aborted_write_does_not_survive() {
    let mut wal = WAL::new();
    wal.begin(1);
    wal.update(1, 0, 0, b"old".to_vec(), b"new".to_vec());
    wal.abort(1);
    assert_eq!(recover(&mut wal)[&0], b"old");
}

#[test]
fn interleaved_losers_are_undone_newest_first() {
    for _ in 0..20 {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.begin(2);
        wal.update(1, 0, 0, vec![0], vec![1]);
        wal.update(2, 0, 0, vec![1], vec![2]);
        assert_eq!(recover(&mut wal)[&0], vec![0]);
    }
}

fn set(a: &[&str]) -> HashSet<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn bcnf_pieces_keep_implied_dependencies() {
    let fds = [FD::new(vec!["a"], vec!["b"]), FD::new(vec!["b"], vec!["c"])];
    for (attrs, _) in decompose_bcnf(&set(&["a", "b", "c", "d"]), &fds) {
        assert_ne!(attrs, set(&["a", "c", "d"]));
    }
}

#[test]
fn spread_out_keys_do_not_blow_up_the_directory() {
    let mut table = ExtendibleHashTable::new();
    for i in 0..4i64 {
        table.insert(i << 20, vec![]);
    }
    assert!(table.global_depth() < 8, "{}", table.global_depth());
}

fn stats(name: &str, tuples: usize) -> RelationStats {
    RelationStats {
        name: name.into(),
        num_tuples: tuples,
        num_pages: tuples / 100 + 1,
        column_stats: HashMap::new(),
    }
}

#[test]
fn join_order_does_not_depend_on_name_order() {
    let mut opt = QueryOptimizer::new();
    let sizes = [("a", 1000), ("b", 10), ("c", 50000), ("d", 200), ("e", 7)];
    for (name, n) in sizes {
        opt.add_relation(stats(name, n));
    }
    let cost = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        opt.optimize_join_order(&names)
            .unwrap()
            .estimate_cost()
            .total()
    };
    let first = cost(&["a", "b", "c", "d", "e"]);
    for order in [["e", "d", "c", "b", "a"], ["c", "a", "e", "b", "d"]] {
        assert_eq!(cost(&order), first);
    }
}

#[test]
fn a_selection_moves_below_a_join() {
    let scan = |n: &str| {
        Box::new(PlanNode::TableScan {
            relation: n.into(),
            stats: stats(n, 100),
        })
    };
    let plan = PlanNode::Selection {
        predicate: "users.age > 30".into(),
        selectivity: 0.1,
        child: Box::new(PlanNode::HashJoin {
            left: scan("users"),
            right: scan("orders"),
            left_key: "id".into(),
            right_key: "user".into(),
        }),
    };
    let got = QueryOptimizer::new().push_selections(plan);
    assert!(matches!(got, PlanNode::HashJoin { .. }), "{got:?}");
}

#[test]
fn blind_writes_can_be_view_serializable() {
    let s = Schedule::new(vec![
        Operation::read(1, "x"),
        Operation::write(2, "x"),
        Operation::write(1, "x"),
        Operation::write(3, "x"),
    ]);
    assert!(!s.is_conflict_serializable() && s.is_view_serializable());
}
