//! Normal forms (1NF through BCNF), functional dependencies, and decomposition.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A functional dependency X → Y.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FD {
    pub lhs: HashSet<String>, // Determinant
    pub rhs: HashSet<String>, // Dependent attributes
}

impl FD {
    pub fn new(lhs: Vec<&str>, rhs: Vec<&str>) -> Self {
        FD {
            lhs: lhs.into_iter().map(|s| s.to_string()).collect(),
            rhs: rhs.into_iter().map(|s| s.to_string()).collect(),
        }
    }

    /// Check if this FD is trivial (rhs ⊆ lhs).
    pub fn is_trivial(&self) -> bool {
        self.rhs.is_subset(&self.lhs)
    }
}

impl fmt::Display for FD {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut lhs: Vec<&str> = self.lhs.iter().map(|s| s.as_str()).collect();
        lhs.sort();
        let mut rhs: Vec<&str> = self.rhs.iter().map(|s| s.as_str()).collect();
        rhs.sort();
        write!(f, "{{{}}} → {{{}}}", lhs.join(", "), rhs.join(", "))
    }
}

/// Compute the closure of a set of attributes under a set of FDs.
pub fn closure(attrs: &HashSet<String>, fds: &[FD]) -> HashSet<String> {
    let mut result = attrs.clone();

    loop {
        let mut changed = false;
        for fd in fds {
            if fd.lhs.is_subset(&result) {
                let new_attrs: HashSet<String> = fd.rhs.difference(&result).cloned().collect();
                if !new_attrs.is_empty() {
                    result.extend(new_attrs);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    result
}

/// Use BTreeSet for HashMap keys so they're hashable.
/// Subsets are enumerated, so larger schemas are not supported.
const MAX_ATTRS: usize = 20;

/// Every non-empty subset of `attrs` with its closure inside `attrs`, smallest
/// first. Empty when there are too many attributes.
fn subset_closures(fds: &[FD], attrs: &HashSet<String>) -> Vec<(HashSet<String>, HashSet<String>)> {
    let mut names: Vec<&String> = attrs.iter().collect();
    names.sort();
    let n = names.len();
    if n > MAX_ATTRS {
        return Vec::new();
    }
    let mut masks: Vec<u32> = (1u32..1 << n).collect();
    masks.sort_by_key(|m| (m.count_ones(), *m));
    masks
        .into_iter()
        .map(|mask| {
            let subset: HashSet<String> = (0..n)
                .filter(|&i| mask & (1 << i) != 0)
                .map(|i| names[i].clone())
                .collect();
            let inside = closure(&subset, fds).intersection(attrs).cloned().collect();
            (subset, inside)
        })
        .collect()
}

/// Find all candidate keys for a relation given its FDs.
pub fn candidate_keys(fds: &[FD], all_attrs: &HashSet<String>) -> Vec<HashSet<String>> {
    let mut keys: Vec<HashSet<String>> = Vec::new();
    // Smallest first, so a superkey with no key inside it is itself a key.
    for (subset, cl) in subset_closures(fds, all_attrs) {
        if cl == *all_attrs && !keys.iter().any(|k| k.is_subset(&subset)) {
            keys.push(subset);
        }
    }
    keys
}

/// Check if a relation is in 1NF.
pub fn is_1nf(schema: &[String]) -> bool {
    !schema.is_empty() && schema.iter().all(|s| !s.is_empty())
}

/// Check if a relation is in 2NF.
pub fn is_2nf(fds: &[FD], all_attrs: &HashSet<String>) -> bool {
    if !is_1nf(&all_attrs.iter().cloned().collect::<Vec<_>>()) || all_attrs.len() > MAX_ATTRS {
        return false;
    }
    let keys = candidate_keys(fds, all_attrs);
    let prime: HashSet<String> = keys.iter().flatten().cloned().collect();
    // No proper part of a key may determine a non-prime attribute, even
    // through other dependencies.
    subset_closures(fds, all_attrs).iter().all(|(part, cl)| {
        !keys.iter().any(|k| part.is_subset(k) && part != k)
            || cl.difference(part).all(|a| prime.contains(a))
    })
}

/// Check third normal form. False above 20 attributes (not supported).
pub fn is_3nf(fds: &[FD], all_attrs: &HashSet<String>) -> bool {
    if all_attrs.len() > MAX_ATTRS {
        return false;
    }
    let keys = candidate_keys(fds, all_attrs);
    let prime: HashSet<String> = keys.iter().flatten().cloned().collect();
    fds.iter().all(|fd| {
        fd.is_trivial()
            || all_attrs.is_subset(&closure(&fd.lhs, fds))
            || fd.rhs.difference(&fd.lhs).all(|a| prime.contains(a))
    })
}

/// Check Boyce-Codd normal form. False above 20 attributes (not supported).
pub fn is_bcnf(fds: &[FD], all_attrs: &HashSet<String>) -> bool {
    all_attrs.len() <= MAX_ATTRS
        && fds
            .iter()
            .all(|fd| fd.is_trivial() || all_attrs.is_subset(&closure(&fd.lhs, fds)))
}

/// BCNF decomposition.
pub fn decompose_bcnf(all_attrs: &HashSet<String>, fds: &[FD]) -> Vec<(HashSet<String>, Vec<FD>)> {
    if all_attrs.len() > MAX_ATTRS {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut queue = vec![all_attrs.clone()];

    while let Some(attrs) = queue.pop() {
        // What the original dependencies imply inside this relation, including
        // what follows through attributes that are no longer in it.
        let closures = subset_closures(fds, &attrs);
        let violator = closures
            .iter()
            .find(|(x, cl)| cl.len() > x.len() && cl.len() < attrs.len());

        match violator {
            None => {
                let projected: Vec<FD> = closures
                    .iter()
                    .filter(|(x, cl)| cl.len() > x.len())
                    .map(|(x, cl)| FD {
                        lhs: x.clone(),
                        rhs: cl.difference(x).cloned().collect(),
                    })
                    .collect();
                result.push((attrs, compute_minimal_cover(&projected)));
            }
            Some((x, cl)) => {
                let rest = attrs.difference(cl).cloned();
                queue.push(cl.clone());
                queue.push(x.iter().cloned().chain(rest).collect());
            }
        }
    }

    result
}

/// 3NF synthesis.
pub fn decompose_3nf(all_attrs: &HashSet<String>, fds: &[FD]) -> Vec<HashSet<String>> {
    if all_attrs.len() > MAX_ATTRS {
        return Vec::new();
    }
    let minimal_cover = compute_minimal_cover(fds);
    let mut result = Vec::new();

    let mut groups: HashMap<Vec<String>, HashSet<String>> = HashMap::new();
    for fd in &minimal_cover {
        let mut lhs: Vec<String> = fd.lhs.iter().cloned().collect();
        lhs.sort();
        groups
            .entry(lhs)
            .or_default()
            .extend(fd.rhs.iter().cloned());
    }

    for (lhs, rhs) in &groups {
        let mut attrs: HashSet<String> = HashSet::new();
        for l in lhs {
            attrs.insert(l.clone());
        }
        attrs.extend(rhs.iter().cloned());
        result.push(attrs);
    }

    let keys = candidate_keys(fds, all_attrs);
    let has_key = result.iter().any(|r| keys.iter().any(|k| k.is_subset(r)));

    if !has_key {
        if let Some(key) = keys.first() {
            result.push(key.clone());
        }
    }

    result
}

/// Compute a minimal cover of a set of FDs.
pub fn compute_minimal_cover(fds: &[FD]) -> Vec<FD> {
    // Step 1: Split RHS
    let mut result: Vec<FD> = Vec::new();
    for fd in fds {
        for attr in &fd.rhs {
            result.push(FD {
                lhs: fd.lhs.clone(),
                rhs: vec![attr.clone()].into_iter().collect(),
            });
        }
    }

    // Step 2: Remove extraneous attributes from LHS
    let mut changed = true;
    while changed {
        changed = false;
        let mut new_result = Vec::new();
        for fd in &result {
            if fd.lhs.len() > 1 {
                let mut found_reduction = None;
                for attr in fd.lhs.clone() {
                    let mut reduced_lhs = fd.lhs.clone();
                    reduced_lhs.remove(&attr);
                    let cl = closure(&reduced_lhs, &result);
                    let rhs_attr = fd.rhs.iter().next().unwrap().clone();
                    if cl.contains(&rhs_attr) {
                        found_reduction = Some(FD {
                            lhs: reduced_lhs,
                            rhs: fd.rhs.clone(),
                        });
                        break;
                    }
                }
                if let Some(reduced) = found_reduction {
                    new_result.push(reduced);
                    changed = true;
                } else {
                    new_result.push(fd.clone());
                }
            } else {
                new_result.push(fd.clone());
            }
        }
        result = new_result;
    }

    // Step 3: Remove redundant FDs
    let mut i = 0;
    while i < result.len() {
        let fd = result.remove(i);
        let rhs_attr = fd.rhs.iter().next().unwrap().clone();
        let cl = closure(&fd.lhs, &result);
        if cl.contains(&rhs_attr) {
            // Redundant
        } else {
            result.insert(i, fd);
            i += 1;
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_set(attrs: &[&str]) -> HashSet<String> {
        attrs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_closure_basic() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let cl = closure(&make_set(&["A"]), &fds);
        assert_eq!(cl, make_set(&["A", "B", "C"]));
    }

    #[test]
    fn test_closure_chain() {
        let fds = vec![
            FD::new(vec!["A"], vec!["B"]),
            FD::new(vec!["B"], vec!["C"]),
            FD::new(vec!["C"], vec!["D"]),
        ];
        let cl = closure(&make_set(&["A"]), &fds);
        assert_eq!(cl, make_set(&["A", "B", "C", "D"]));
    }

    #[test]
    fn test_closure_no_change() {
        let fds = vec![FD::new(vec!["A"], vec!["B"])];
        let cl = closure(&make_set(&["C"]), &fds);
        assert_eq!(cl, make_set(&["C"]));
    }

    #[test]
    fn test_fd_trivial() {
        let fd = FD::new(vec!["A", "B"], vec!["A"]);
        assert!(fd.is_trivial());
        let fd2 = FD::new(vec!["A"], vec!["B"]);
        assert!(!fd2.is_trivial());
    }

    #[test]
    fn test_candidate_keys() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        let keys = candidate_keys(&fds, &all);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0], make_set(&["A"]));
    }

    #[test]
    fn test_candidate_keys_composite() {
        let fds = vec![FD::new(vec!["A", "B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        let keys = candidate_keys(&fds, &all);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0], make_set(&["A", "B"]));
    }

    #[test]
    fn test_is_1nf() {
        assert!(is_1nf(&["A".into(), "B".into()]));
        assert!(!is_1nf(&[]));
    }

    #[test]
    fn test_is_2nf_violation() {
        let fds = vec![
            FD::new(vec!["A", "B"], vec!["C"]),
            FD::new(vec!["A"], vec!["C"]),
        ];
        let all = make_set(&["A", "B", "C"]);
        assert!(!is_2nf(&fds, &all));
    }

    #[test]
    fn test_is_2nf_ok() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["A"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        assert!(is_2nf(&fds, &all));
    }

    #[test]
    fn test_is_3nf_transitive() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        assert!(!is_3nf(&fds, &all));
    }

    #[test]
    fn test_is_3nf_ok() {
        let fds = vec![FD::new(vec!["A"], vec!["B"])];
        let all = make_set(&["A", "B"]);
        assert!(is_3nf(&fds, &all));
    }

    #[test]
    fn test_is_bcnf_yes() {
        let fds = vec![FD::new(vec!["A"], vec!["B"])];
        let all = make_set(&["A", "B"]);
        assert!(is_bcnf(&fds, &all));
    }

    #[test]
    fn test_is_bcnf_no() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        assert!(!is_bcnf(&fds, &all));
    }

    #[test]
    fn test_decompose_bcnf() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        let result = decompose_bcnf(&all, &fds);
        assert!(result.len() >= 2);
        for (attrs, rel_fds) in &result {
            assert!(is_bcnf(rel_fds, attrs));
        }
    }

    #[test]
    fn test_decompose_3nf() {
        let fds = vec![FD::new(vec!["A"], vec!["B"]), FD::new(vec!["B"], vec!["C"])];
        let all = make_set(&["A", "B", "C"]);
        let result = decompose_3nf(&all, &fds);
        assert!(!result.is_empty());
        let keys = candidate_keys(&fds, &all);
        assert!(result.iter().any(|r| keys.iter().any(|k| k.is_subset(r))));
    }

    #[test]
    fn test_minimal_cover() {
        let fds = vec![
            FD::new(vec!["A"], vec!["B"]),
            FD::new(vec!["A"], vec!["C"]),
            FD::new(vec!["B"], vec!["C"]),
        ];
        let mc = compute_minimal_cover(&fds);
        assert!(mc.len() <= 2);
    }
}
