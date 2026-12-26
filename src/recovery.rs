//! Recovery: Write-Ahead Logging (WAL) basics and ARIES-style redo/undo.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A log record in the WAL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LogRecord {
    /// Transaction started.
    Begin { lsn: u64, txn: usize },
    /// Update operation.
    Update {
        lsn: u64,
        txn: usize,
        page_id: usize,
        offset: usize,
        before: Vec<u8>, // Undo information
        after: Vec<u8>,  // Redo information
    },
    /// Transaction committed.
    Commit { lsn: u64, txn: usize },
    /// Transaction aborted/rolled back.
    Abort { lsn: u64, txn: usize },
    /// Checkpoint.
    Checkpoint { lsn: u64, active_txns: Vec<usize> },
    /// Compensation log record (for ARIES undo).
    CLR {
        lsn: u64,
        txn: usize,
        undo_next_lsn: Option<u64>, // Next LSN to undo in ARIES
        page_id: usize,
        offset: usize,
        after: Vec<u8>, // Redo info for the compensation
    },
}

impl LogRecord {
    pub fn lsn(&self) -> u64 {
        match self {
            LogRecord::Begin { lsn, .. } => *lsn,
            LogRecord::Update { lsn, .. } => *lsn,
            LogRecord::Commit { lsn, .. } => *lsn,
            LogRecord::Abort { lsn, .. } => *lsn,
            LogRecord::Checkpoint { lsn, .. } => *lsn,
            LogRecord::CLR { lsn, .. } => *lsn,
        }
    }

    pub fn txn(&self) -> Option<usize> {
        match self {
            LogRecord::Begin { txn, .. } => Some(*txn),
            LogRecord::Update { txn, .. } => Some(*txn),
            LogRecord::Commit { txn, .. } => Some(*txn),
            LogRecord::Abort { txn, .. } => Some(*txn),
            LogRecord::CLR { txn, .. } => Some(*txn),
            LogRecord::Checkpoint { .. } => None,
        }
    }
}

/// Write-Ahead Log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WAL {
    records: Vec<LogRecord>,
    next_lsn: u64,
    /// Tracks the last LSN for each transaction.
    last_lsn: HashMap<usize, u64>,
    /// Page-level LSN tracking (for ARIES).
    page_lsn: HashMap<usize, u64>,
}

impl Default for WAL {
    fn default() -> Self {
        Self::new()
    }
}

impl WAL {
    pub fn new() -> Self {
        WAL {
            records: Vec::new(),
            next_lsn: 1,
            last_lsn: HashMap::new(),
            page_lsn: HashMap::new(),
        }
    }

    fn alloc_lsn(&mut self) -> u64 {
        let lsn = self.next_lsn;
        self.next_lsn += 1;
        lsn
    }

    pub fn begin(&mut self, txn: usize) -> u64 {
        let lsn = self.alloc_lsn();
        self.records.push(LogRecord::Begin { lsn, txn });
        self.last_lsn.insert(txn, lsn);
        lsn
    }

    pub fn update(
        &mut self,
        txn: usize,
        page_id: usize,
        offset: usize,
        before: Vec<u8>,
        after: Vec<u8>,
    ) -> u64 {
        let lsn = self.alloc_lsn();
        self.records.push(LogRecord::Update {
            lsn,
            txn,
            page_id,
            offset,
            before,
            after,
        });
        self.last_lsn.insert(txn, lsn);
        self.page_lsn.insert(page_id, lsn);
        lsn
    }

    pub fn commit(&mut self, txn: usize) -> u64 {
        let lsn = self.alloc_lsn();
        self.records.push(LogRecord::Commit { lsn, txn });
        self.last_lsn.insert(txn, lsn);
        lsn
    }

    pub fn abort(&mut self, txn: usize) -> u64 {
        let lsn = self.alloc_lsn();
        self.records.push(LogRecord::Abort { lsn, txn });
        self.last_lsn.insert(txn, lsn);
        lsn
    }

    pub fn checkpoint(&mut self, active_txns: Vec<usize>) -> u64 {
        let lsn = self.alloc_lsn();
        self.records
            .push(LogRecord::Checkpoint { lsn, active_txns });
        lsn
    }

    pub fn clr(
        &mut self,
        txn: usize,
        undo_next_lsn: Option<u64>,
        page_id: usize,
        offset: usize,
        after: Vec<u8>,
    ) -> u64 {
        let lsn = self.alloc_lsn();
        self.records.push(LogRecord::CLR {
            lsn,
            txn,
            undo_next_lsn,
            page_id,
            offset,
            after,
        });
        self.last_lsn.insert(txn, lsn);
        self.page_lsn.insert(page_id, lsn);
        lsn
    }

    pub fn records(&self) -> &[LogRecord] {
        &self.records
    }

    pub fn last_lsn(&self, txn: usize) -> Option<u64> {
        self.last_lsn.get(&txn).copied()
    }

    pub fn page_lsn(&self, page_id: usize) -> Option<u64> {
        self.page_lsn.get(&page_id).copied()
    }

    /// ARIES analysis: which transactions lost and which pages were written.
    ///
    /// The whole log is read. A checkpoint here records no dirty page table,
    /// so nothing before it can be assumed to be on disk.
    pub fn analyze(&self) -> AnalysisResult {
        let mut active_txns: HashMap<usize, u64> = HashMap::new(); // txn -> last lsn
        let mut dirty_pages: HashMap<usize, u64> = HashMap::new(); // page_id -> rec_lsn
        let mut committed: HashSet<usize> = HashSet::new();
        let mut aborted: HashSet<usize> = HashSet::new();

        for record in &self.records {
            match record {
                LogRecord::Begin { lsn, txn } => {
                    active_txns.insert(*txn, *lsn);
                }
                LogRecord::Update {
                    lsn, txn, page_id, ..
                }
                | LogRecord::CLR {
                    lsn, txn, page_id, ..
                } => {
                    active_txns.insert(*txn, *lsn);
                    dirty_pages.entry(*page_id).or_insert(*lsn);
                }
                LogRecord::Commit { txn, .. } => {
                    active_txns.remove(txn);
                    committed.insert(*txn);
                }
                LogRecord::Abort { txn, .. } => {
                    active_txns.remove(txn);
                    aborted.insert(*txn);
                }
                LogRecord::Checkpoint {
                    active_txns: txns, ..
                } => {
                    for &txn in txns {
                        if !committed.contains(&txn) && !aborted.contains(&txn) {
                            active_txns.entry(txn).or_insert(0);
                        }
                    }
                }
            }
        }

        AnalysisResult {
            active_txns,
            dirty_pages,
            committed,
            aborted,
        }
    }

    /// Redo: repeat history from the start of the log. An `Abort` record rolls
    /// its transaction back at that point, so later writes are not disturbed.
    pub fn redo(&self, analysis: &AnalysisResult, pages: &mut HashMap<usize, Vec<u8>>) {
        // Updates not yet compensated, per transaction.
        let mut open: HashMap<usize, Vec<&LogRecord>> = HashMap::new();
        for record in &self.records {
            match record {
                LogRecord::Begin { txn, .. } | LogRecord::Commit { txn, .. } => {
                    open.remove(txn);
                }
                LogRecord::Update {
                    txn,
                    page_id,
                    offset,
                    after,
                    ..
                } => {
                    open.entry(*txn).or_default().push(record);
                    if analysis.dirty_pages.contains_key(page_id) {
                        write_at(pages, *page_id, *offset, after);
                    }
                }
                LogRecord::CLR {
                    txn,
                    page_id,
                    offset,
                    after,
                    ..
                } => {
                    open.entry(*txn).or_default().pop();
                    if analysis.dirty_pages.contains_key(page_id) {
                        write_at(pages, *page_id, *offset, after);
                    }
                }
                LogRecord::Abort { txn, .. } => {
                    for update in open.remove(txn).unwrap_or_default().into_iter().rev() {
                        if let Some((page_id, offset, image)) = before_image(update) {
                            if analysis.dirty_pages.contains_key(&page_id) {
                                write_at(pages, page_id, offset, &image);
                            }
                        }
                    }
                }
                LogRecord::Checkpoint { .. } => {}
            }
        }
    }

    /// Undo the losers' updates, newest first across all of them, logging a
    /// CLR for each. Assumes strict two-phase locking: no other transaction
    /// wrote the same bytes after a loser did.
    pub fn undo(
        &mut self,
        analysis: &AnalysisResult,
        pages: &mut HashMap<usize, Vec<u8>>,
    ) -> Vec<LogRecord> {
        let mut open: HashMap<usize, Vec<LogRecord>> = HashMap::new();
        for record in &self.records {
            let Some(txn) = record.txn() else { continue };
            if !analysis.active_txns.contains_key(&txn) {
                continue;
            }
            match record {
                LogRecord::Update { .. } => open.entry(txn).or_default().push(record.clone()),
                LogRecord::CLR { .. } => {
                    open.entry(txn).or_default().pop();
                }
                LogRecord::Begin { .. } | LogRecord::Commit { .. } | LogRecord::Abort { .. } => {
                    open.remove(&txn);
                }
                LogRecord::Checkpoint { .. } => {}
            }
        }

        let mut work: Vec<(u64, usize, Option<u64>, LogRecord)> = Vec::new();
        for (&txn, updates) in &open {
            let mut previous = None;
            for update in updates {
                work.push((update.lsn(), txn, previous, update.clone()));
                previous = Some(update.lsn());
            }
        }
        work.sort_by_key(|w| std::cmp::Reverse(w.0));

        let mut clrs = Vec::new();
        for (_, txn, undo_next_lsn, update) in work {
            if let Some((page_id, offset, image)) = before_image(&update) {
                write_at(pages, page_id, offset, &image);
                self.clr(txn, undo_next_lsn, page_id, offset, image);
                clrs.extend(self.records.last().cloned());
            }
        }

        let mut losers: Vec<usize> = analysis.active_txns.keys().copied().collect();
        losers.sort_unstable();
        for txn in losers {
            self.abort(txn);
        }

        clrs
    }
}

/// The page, offset and bytes that reverse an update. A shorter `before` than
/// `after` is padded with zeros.
fn before_image(record: &LogRecord) -> Option<(usize, usize, Vec<u8>)> {
    match record {
        LogRecord::Update {
            page_id,
            offset,
            before,
            after,
            ..
        } => {
            let mut image = before.clone();
            image.resize(before.len().max(after.len()), 0);
            Some((*page_id, *offset, image))
        }
        _ => None,
    }
}

/// Largest page this simulation will grow.
const MAX_PAGE: usize = 1 << 24;

/// Write `bytes` into a page, growing it. A write past `MAX_PAGE` is ignored.
fn write_at(pages: &mut HashMap<usize, Vec<u8>>, page_id: usize, offset: usize, bytes: &[u8]) {
    let Some(end) = offset.checked_add(bytes.len()).filter(|&e| e <= MAX_PAGE) else {
        return;
    };
    let page = pages.entry(page_id).or_default();
    if page.len() < end {
        page.resize(end, 0);
    }
    page[offset..end].copy_from_slice(bytes);
}

/// Result of the analysis phase.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub active_txns: HashMap<usize, u64>,
    pub dirty_pages: HashMap<usize, u64>,
    pub committed: HashSet<usize>,
    pub aborted: HashSet<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wal_basic() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![0], vec![42]);
        wal.commit(1);

        assert_eq!(wal.records().len(), 3);
        assert!(matches!(wal.records()[0], LogRecord::Begin { txn: 1, .. }));
        assert!(matches!(wal.records()[1], LogRecord::Update { .. }));
        assert!(matches!(wal.records()[2], LogRecord::Commit { txn: 1, .. }));
    }

    #[test]
    fn test_wal_abort() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![0, 0], vec![1, 2]);
        wal.abort(1);

        assert_eq!(wal.records().len(), 3);
    }

    #[test]
    fn test_analysis() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.begin(2);
        wal.update(1, 0, 0, vec![0], vec![1]); // T1 updates page 0
        wal.commit(1);
        wal.update(2, 1, 0, vec![0], vec![2]); // T2 updates page 1
                                               // T2 is still active (no commit)

        let analysis = wal.analyze();
        assert!(analysis.committed.contains(&1));
        assert!(analysis.active_txns.contains_key(&2));
        assert!(analysis.dirty_pages.contains_key(&1));
    }

    #[test]
    fn test_redo() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![0, 0, 0], vec![10, 20, 30]);
        wal.commit(1);

        let analysis = wal.analyze();
        let mut pages = HashMap::new();
        wal.redo(&analysis, &mut pages);

        assert_eq!(pages[&0], vec![10, 20, 30]);
    }

    #[test]
    fn test_undo() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![5, 5, 5], vec![10, 20, 30]);
        // T1 not committed (loser)

        let analysis = wal.analyze();
        let mut pages = HashMap::new();
        // First redo
        wal.redo(&analysis, &mut pages);
        assert_eq!(pages[&0], vec![10, 20, 30]);

        // Then undo
        let clrs = wal.undo(&analysis, &mut pages);
        assert_eq!(pages[&0], vec![5, 5, 5]); // Restored
        assert!(!clrs.is_empty());
    }

    #[test]
    fn test_checkpoint() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![0], vec![1]);
        wal.checkpoint(vec![1]); // T1 is active
        wal.commit(1);

        let analysis = wal.analyze();
        assert!(analysis.committed.contains(&1));
    }

    #[test]
    fn test_clr_written() {
        let mut wal = WAL::new();
        wal.begin(1);
        wal.update(1, 0, 0, vec![1, 2], vec![3, 4]);
        // T1 is a loser

        let analysis = wal.analyze();
        let mut pages = HashMap::new();
        wal.redo(&analysis, &mut pages);
        let _clrs = wal.undo(&analysis, &mut pages);

        // Verify CLR was written
        let has_clr = wal
            .records()
            .iter()
            .any(|r| matches!(r, LogRecord::CLR { .. }));
        assert!(has_clr);
    }
}
