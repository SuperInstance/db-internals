//! Against brute force on small random inputs.
use db_internals::query_opt::{PlanNode, RelationStats};
use db_internals::*;
use std::collections::{BTreeMap, HashMap, HashSet};

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n) as usize
    }
}

#[test]
fn indexes_match_a_map() {
    let mut r = Rng(51);
    for _ in 0..100 {
        let mut map = BTreeMap::new();
        let mut tree = BTree::with_order(3 + r.below(3));
        let mut hash = ExtendibleHashTable::new();
        for _ in 0..60 {
            let key = (r.below(80) as i64 - 40) << (r.below(2) * 20);
            let value = vec![r.below(200) as u8];
            map.insert(key, value.clone());
            tree.insert(key, value.clone());
            hash.insert(key, value);
        }
        for (k, v) in &map {
            assert_eq!(tree.search(*k), Some(v));
            assert_eq!(hash.get(*k), Some(v));
        }
        assert_eq!(tree.keys(), map.keys().copied().collect::<Vec<_>>());
        assert!(hash.global_depth() < 16);
    }
}

/// Random histories under strict locking: after recovery from any flushed
/// state, a byte holds the last committed write to it.
#[test]
fn recovery_keeps_exactly_the_committed_writes() {
    let mut r = Rng(52);
    for _ in 0..500 {
        let mut wal = WAL::new();
        let mut committed = [0u8; 6];
        let mut now = [0u8; 6];
        // Transaction -> the bytes it has locked.
        let mut live: BTreeMap<usize, HashSet<usize>> = BTreeMap::new();
        let mut next = 0;
        for _ in 0..25 {
            match r.below(10) {
                0 | 1 => {
                    wal.begin(next);
                    live.insert(next, HashSet::new());
                    next += 1;
                }
                2..=5 => {
                    let Some(&t) = live.keys().nth(r.below(1 + live.len() as u64)) else {
                        continue;
                    };
                    let at = r.below(6);
                    if live.iter().any(|(&u, held)| u != t && held.contains(&at)) {
                        continue;
                    }
                    let value = 1 + r.below(200) as u8;
                    wal.update(t, at / 3, at % 3, vec![now[at]], vec![value]);
                    now[at] = value;
                    live.get_mut(&t).unwrap().insert(at);
                }
                6 | 7 => {
                    if let Some((t, held)) = live.pop_first() {
                        wal.commit(t);
                        for at in held {
                            committed[at] = now[at];
                        }
                    }
                }
                8 => {
                    if let Some((t, held)) = live.pop_last() {
                        wal.abort(t);
                        for at in held {
                            now[at] = committed[at];
                        }
                    }
                }
                _ => {
                    wal.checkpoint(live.keys().copied().collect());
                }
            }
        }
        // Recover twice: recovery must also survive its own log.
        for _ in 0..2 {
            let analysis = wal.analyze();
            let mut pages = HashMap::new();
            wal.redo(&analysis, &mut pages);
            wal.undo(&analysis, &mut pages);
            for (at, want) in committed.iter().enumerate() {
                let got = pages.get(&(at / 3)).and_then(|p| p.get(at % 3));
                assert_eq!(got.copied().unwrap_or(0), *want, "{:?}", wal.records());
            }
        }
    }
}

const NAMES: [&str; 5] = ["a", "b", "c", "d", "e"];

fn members(mask: usize) -> HashSet<String> {
    (0..5)
        .filter(|i| mask >> i & 1 == 1)
        .map(|i| NAMES[i].to_string())
        .collect()
}

/// Is every dependency inside `attrs` from a superkey of it?
fn pieces_are_bcnf(attrs: &HashSet<String>, fds: &[FD]) -> bool {
    (1..32)
        .map(members)
        .filter(|x| x.is_subset(attrs))
        .all(|x| {
            let inside: HashSet<String> = closure(&x, fds).intersection(attrs).cloned().collect();
            inside == x || inside == *attrs
        })
}

#[test]
fn decomposition_is_bcnf_and_lossless() {
    let mut r = Rng(53);
    let all = members(31);
    for _ in 0..300 {
        let fds: Vec<FD> = (0..r.below(5))
            .map(|_| FD {
                lhs: members(1 + r.below(31)),
                rhs: members(1 << r.below(5)),
            })
            .collect();
        let pieces = decompose_bcnf(&all, &fds);
        for (attrs, kept) in &pieces {
            assert!(pieces_are_bcnf(attrs, &fds), "{attrs:?} {fds:?}");
            // The listed dependencies say all that holds inside the piece.
            for x in (1..32).map(members).filter(|x| x.is_subset(attrs)) {
                let want: HashSet<_> = closure(&x, &fds).intersection(attrs).cloned().collect();
                assert_eq!(closure(&x, kept), want);
            }
        }
        // Chase: one row per piece, value 0 meaning "the true value".
        let mut rows: Vec<Vec<usize>> = pieces
            .iter()
            .enumerate()
            .map(|(p, (attrs, _))| {
                (0..5)
                    .map(|i| if attrs.contains(NAMES[i]) { 0 } else { p + 1 })
                    .collect()
            })
            .collect();
        let cols = |s: &HashSet<String>| -> Vec<usize> {
            (0..5).filter(|&i| s.contains(NAMES[i])).collect()
        };
        for _ in 0..30 {
            for fd in &fds {
                for p in 0..rows.len() {
                    for q in 0..rows.len() {
                        if cols(&fd.lhs).iter().all(|&i| rows[p][i] == rows[q][i]) {
                            for i in cols(&fd.rhs) {
                                let (old, new) =
                                    (rows[p][i].max(rows[q][i]), rows[p][i].min(rows[q][i]));
                                for row in &mut rows {
                                    if row[i] == old {
                                        row[i] = new;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            rows.iter().any(|row| row.iter().all(|&v| v == 0)),
            "{fds:?}"
        );
    }
}

#[test]
fn third_normal_form_synthesis() {
    let mut r = Rng(56);
    let all = members(31);
    for _ in 0..300 {
        let fds: Vec<FD> = (0..r.below(5))
            .map(|_| FD {
                lhs: members(1 + r.below(31)),
                rhs: members(1 << r.below(5)),
            })
            .collect();
        let pieces = decompose_3nf(&all, &fds);
        // Some piece is a key of the whole, which makes the join lossless.
        assert!(pieces.iter().any(|p| closure(p, &fds) == all), "{fds:?}");
        // Dependencies are preserved: the closure grown piece by piece is the same.
        for x in (1..32).map(members) {
            let mut got = x.clone();
            for _ in 0..5 {
                for p in &pieces {
                    let part: HashSet<String> = got.intersection(p).cloned().collect();
                    got.extend(closure(&part, &fds).intersection(p).cloned());
                }
            }
            assert_eq!(got, closure(&x, &fds), "{fds:?}");
        }
        // Each piece is in 3NF by definition.
        let subsets: Vec<_> = (1..32).map(members).collect();
        for p in &pieces {
            let inside = |x: &HashSet<String>| -> HashSet<String> {
                closure(x, &fds).intersection(p).cloned().collect()
            };
            let supers: Vec<_> = subsets
                .iter()
                .filter(|x| x.is_subset(p) && inside(x) == *p)
                .collect();
            let prime: HashSet<&String> = supers
                .iter()
                .filter(|k| !supers.iter().any(|s| s.len() < k.len() && s.is_subset(k)))
                .flat_map(|k| k.iter())
                .collect();
            for x in subsets.iter().filter(|x| x.is_subset(p) && inside(x) != *p) {
                assert!(
                    inside(x).difference(x).all(|a| prime.contains(a)),
                    "{fds:?}"
                );
            }
        }
    }
}

/// Every tree of hash joins over the set `mask`.
fn all_trees(mask: usize, scans: &[PlanNode]) -> Vec<PlanNode> {
    if mask.is_power_of_two() {
        return vec![scans[mask.trailing_zeros() as usize].clone()];
    }
    let mut trees = Vec::new();
    let mut sub = (mask - 1) & mask;
    while sub > 0 {
        for left in all_trees(sub, scans) {
            for right in all_trees(mask ^ sub, scans) {
                trees.push(PlanNode::HashJoin {
                    left: Box::new(left.clone()),
                    right: Box::new(right),
                    left_key: "id".into(),
                    right_key: "id".into(),
                });
            }
        }
        sub = (sub - 1) & mask;
    }
    trees
}

#[test]
fn join_order_matches_every_tree() {
    let mut r = Rng(54);
    for _ in 0..100 {
        let n = 2 + r.below(3);
        let mut optimizer = QueryOptimizer::new();
        let scans: Vec<PlanNode> = (0..n)
            .map(|i| {
                let stats = RelationStats {
                    name: NAMES[i].into(),
                    num_tuples: 1 + r.below(100_000),
                    num_pages: 1 + r.below(1000),
                    column_stats: HashMap::new(),
                };
                optimizer.add_relation(stats.clone());
                PlanNode::TableScan {
                    relation: NAMES[i].into(),
                    stats,
                }
            })
            .collect();
        let names: Vec<String> = NAMES[..n].iter().map(|s| s.to_string()).collect();
        let got = optimizer.optimize_join_order(&names).unwrap();
        let best = all_trees((1 << n) - 1, &scans)
            .iter()
            .map(|p| p.estimate_cost().total())
            .fold(f64::INFINITY, f64::min);
        assert_eq!(got.estimate_cost().total(), best);
    }
}

/// With no blind writes, view and conflict serializability agree.
#[test]
fn view_equals_conflict_without_blind_writes() {
    let mut r = Rng(55);
    let (mut yes, mut no) = (0, 0);
    for _ in 0..2000 {
        let mut ops = Vec::new();
        let mut seen = HashSet::new();
        for _ in 0..7 {
            let (t, item) = (r.below(3), ["x", "y"][r.below(2)]);
            if seen.insert((t, item)) {
                ops.push(Operation::read(t, item));
            }
            if r.below(2) == 0 {
                ops.push(Operation::write(t, item));
            }
        }
        let s = Schedule::new(ops);
        assert_eq!(
            s.is_view_serializable(),
            s.is_conflict_serializable(),
            "{s:?}"
        );
        if s.is_conflict_serializable() {
            yes += 1;
        } else {
            no += 1;
        }
    }
    assert!(yes > 100 && no > 100);
}
