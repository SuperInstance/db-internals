# Changelog

## 0.1.1

Fixed:

- Recovery did not redo committed updates made before a checkpoint.
- Writes of aborted transactions survived recovery.
- Interleaved losing transactions were undone in an arbitrary order.
- `decompose_bcnf` lost implied dependencies and could return pieces that were not in BCNF.
- `is_2nf` and `is_3nf` judged some dependencies wrongly.
- `ExtendibleHashTable` grew a huge directory for keys that differ only in high bits.
- `optimize_join_order` depended on the order of the names and skipped plans.
- `push_selections` moved nothing.
- `is_view_serializable` ran the conflict serializability test.

Changed:

- New `Schedule::view_serializability` returns `None` when it does not decide.
- Limits: 16 relations for join ordering, 20 attributes for normal forms.
- Licence is MIT.
