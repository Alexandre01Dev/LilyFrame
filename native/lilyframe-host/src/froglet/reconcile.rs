//! A page script that builds part of its page again from nothing at each change (the worst page: 3,000 rows and a
//! 3,000-line text rebuilt at each hover, two rows changed) sent all of it to the host each time: 57,000 nodes in
//! `insert` records, which the host built a record tree for, read, matched to the elements it had
//! (`LiveSite::reconcile`) and renamed, a fifth of a second a hover. The world matches them itself at the end of the
//! turn (`FrogletWorld::settle`): a subtree the turn put in a page element in place of the one it took out of it, the
//! same in shape, takes the ids the host knows the old one by (`Alias::Took`), and the host hears only what differs
//! (`attr` and `data` records). The logic's nodes stay what it built: only the ids the host knows them by change.
//! A large subtree's `insert` record is written at the end of the turn (`DEFER_NODES`), so that a matched one never is.

use super::{Alias, FrogletWorld, IdMap, IdSet};
use crate::record::{Node as SentNode, NodeKind, Record};
use std::time::Instant;

/// A subtree put in the page this large or larger has its `insert` record written at the end of the turn: matched to
/// the one it replaced, it is never written.
const DEFER_NODES: usize = 64;

/// Elements whose subtrees are never matched: what they hold is more than their attributes say (a field's value, a
/// canvas's picture, a frame's page, a sheet's or a script's text), as the host's `holds_more_than_attributes`.
const HOLDS_MORE: &[&str] = &[
    "input", "textarea", "select", "option", "canvas", "iframe", "frame", "video", "audio", "object", "embed", "style",
    "link", "script", "template", "slot", "dialog", "details",
];

/// What the turn changed of the page's structure, for `settle`.
#[derive(Default)]
pub(super) struct Batch {
    /// Each page element whose children the turn changed: its children before the first change, and the records that
    /// changed them (their indices in `records`).
    parents: IdMap<i32, (Vec<i32>, Vec<usize>)>,
    /// The subtrees the turn took out of the page, and whether anything in them changed since.
    removed: IdMap<i32, bool>,
    /// The subtrees the turn put in the page from outside it, that nothing in the page changed in since.
    inserted: IdMap<i32, Inserted>,
    /// The size of the inserts not written yet, about as JSON has them (`records_bytes`).
    pub(super) deferred_bytes: usize,
}

#[derive(Clone, Copy)]
struct Inserted {
    /// Its `insert` record's index in `records`.
    at: usize,
    /// Whether that record waits for the end of the turn (its node a placeholder until then).
    deferred: bool,
    /// Its size, when it waits.
    bytes: usize,
    /// Whether none of its nodes was ever sent to the host.
    fresh: bool,
}

impl FrogletWorld {
    /// Before `e` changes: when it is in the page, the subtree put in the page this turn that holds it has its record
    /// written as it is now, and is no longer matched; out of it, the subtree taken out this turn that holds it is
    /// marked changed. Whether `e` is in the page.
    pub(super) fn touch(&mut self, e: i32) -> bool {
        let top = self.top_of(e);
        let in_page = self.nodes.contains_key(&e) && Some(top) == self.page_top();
        if self.dom.is_none() {
            return in_page;
        }
        if in_page {
            if !self.batch.inserted.is_empty() {
                let mut at = Some(e);
                let mut steps = 0;
                while let Some(a) = at {
                    if let Some(ins) = self.batch.inserted.remove(&a)
                        && ins.deferred
                    {
                        self.batch.deferred_bytes -= ins.bytes;
                        self.write_insert(a, ins.at);
                    }
                    at = self.nodes.get(&a).and_then(|n| n.parent);
                    steps += 1;
                    if steps > 4096 {
                        break;
                    }
                }
            }
        } else if let Some(changed) = self.batch.removed.get_mut(&top) {
            *changed = true;
        }
        in_page
    }

    /// `p`, an element of the page, has its children changed by the record written next.
    pub(super) fn note_children(&mut self, p: i32) {
        if self.dom.is_none() {
            return;
        }
        self.web_content(p);
        let at = self.records.len();
        match self.batch.parents.get_mut(&p) {
            Some((_, records)) => records.push(at),
            None => {
                let before = self.nodes.get(&p).map(|n| n.children.clone()).unwrap_or_default();
                self.batch.parents.insert(p, (before, vec![at]));
            }
        }
    }

    /// `e` taken out of the page by the record written next (its own `remove`, or its parent emptied).
    pub(super) fn note_removed(&mut self, e: i32) {
        if self.dom.is_some() {
            self.batch.removed.insert(e, false);
        }
    }

    /// `m` put somewhere else: a subtree the turn took out of the page or put in it is no longer one that may be
    /// matched (the latter's record written as it is now).
    pub(super) fn note_placed(&mut self, m: i32) {
        if let Some(changed) = self.batch.removed.get_mut(&m) {
            *changed = true;
        }
        if let Some(ins) = self.batch.inserted.remove(&m)
            && ins.deferred
        {
            self.batch.deferred_bytes -= ins.bytes;
            self.write_insert(m, ins.at);
        }
    }

    /// The `insert` record of `m`, put in `parent` (before `before`) from outside the page: written now, or, for a large
    /// subtree, at the end of the turn unless it is matched to the one it replaced (`settle`).
    pub(super) fn record_insert(&mut self, parent: i32, before: Option<i32>, m: i32) {
        if self.dom.is_none() {
            let t = Instant::now();
            let n = self.sent_node(m);
            self.writing += t.elapsed();
            self.record(Record::Insert { p: parent, b: before, n });
            return;
        }
        let (count, bytes, fresh) = self.sent_extent(m);
        let at = self.records.len();
        if count >= DEFER_NODES {
            self.record(Record::Insert { p: parent, b: before, n: SentNode { id: m, kind: NodeKind::Text(String::new()) } });
            self.batch.deferred_bytes += bytes;
            self.batch.inserted.insert(m, Inserted { at, deferred: true, bytes, fresh });
        } else {
            let t = Instant::now();
            let n = self.sent_node(m);
            self.writing += t.elapsed();
            self.record(Record::Insert { p: parent, b: before, n });
            self.batch.inserted.insert(m, Inserted { at, deferred: false, bytes: 0, fresh });
        }
    }

    /// How many nodes `m`'s subtree has, about how large its `insert` record's JSON is, and whether none of its nodes
    /// was ever sent to the host.
    fn sent_extent(&self, m: i32) -> (usize, usize, bool) {
        let (mut count, mut bytes, mut fresh) = (0usize, 0usize, true);
        let mut stack = vec![m];
        while let Some(n) = stack.pop() {
            let Some(node) = self.nodes.get(&n) else { continue };
            count += 1;
            fresh &= node.alias == Alias::Fresh;
            bytes += 24 + node.tag.as_ref().map_or(0, String::len) + node.text.as_ref().map_or(0, String::len);
            bytes += node.attrs.iter().map(|(k, v)| k.len() + v.len() + 6).sum::<usize>();
            stack.extend(node.children.iter().copied());
        }
        (count, bytes, fresh)
    }

    /// The `insert` record at `at` written with `m`'s subtree as it is now.
    fn write_insert(&mut self, m: i32, at: usize) {
        let t = Instant::now();
        let n = self.sent_node(m);
        self.writing += t.elapsed();
        let Some(record) = self.records.get_mut(at) else { return };
        let placeholder = record.size();
        if let Record::Insert { n: slot, .. } = record {
            *slot = n;
        }
        // (Counted already as its placeholder: counted again as it is now.)
        let (counted, bytes) = self.records_counted.get();
        if at < counted {
            self.records_counted.set((counted, bytes - placeholder + record.size()));
        }
    }

    /// The end of the turn: each page element whose children the turn replaced by subtrees the same in shape as the ones
    /// it took out keeps the old ones for the host: their records are dropped, the new subtrees take the old ones' ids,
    /// and the host hears what differs. The other inserts waiting are written.
    pub(super) fn settle(&mut self) {
        if self.dom.is_none() {
            return;
        }
        let batch = std::mem::take(&mut self.batch);
        if batch.parents.is_empty() && batch.inserted.is_empty() {
            return;
        }
        let mut dropped: IdSet<usize> = IdSet::default();
        let mut differences = Vec::new();
        let mut matched: IdSet<i32> = IdSet::default();
        let mut parents: Vec<i32> = batch.parents.keys().copied().collect();
        parents.sort_unstable();
        for p in parents {
            let (before, records) = &batch.parents[&p];
            let Some(pairs) = self.pairs(p, before, records, &batch) else { continue };
            let (found, mut nodes) = (differences.len(), Vec::new());
            if !pairs.iter().all(|&(x, a)| self.compare(x, a, &mut differences, &mut nodes)) {
                differences.truncate(found);
                continue;
            }
            dropped.extend(records.iter().copied());
            self.give_ids(&nodes);
            matched.extend(pairs.iter().map(|&(_, a)| a));
        }
        let mut waiting: Vec<(usize, i32)> =
            batch.inserted.iter().filter(|(a, i)| i.deferred && !matched.contains(a)).map(|(&a, i)| (i.at, a)).collect();
        waiting.sort_unstable();
        for (at, m) in waiting {
            self.write_insert(m, at);
        }
        if !dropped.is_empty() || !differences.is_empty() {
            let mut at = 0;
            self.records.retain(|_| {
                at += 1;
                !dropped.contains(&(at - 1))
            });
            self.records.extend(differences);
            self.records_counted.set((0, 0));
        }
    }

    /// `p`'s children before the turn matched to its children now, when the turn replaced each one it replaced by a
    /// subtree put there from outside the page and untouched since, the old one taken out and untouched since, and every
    /// record that changed `p`'s children is one of theirs. (Whether each pair is the same in shape: `compare`.)
    fn pairs(&self, p: i32, before: &[i32], records: &[usize], batch: &Batch) -> Option<Vec<(i32, i32)>> {
        if !self.in_page(p) {
            return None;
        }
        let after = &self.nodes.get(&p)?.children;
        if after.len() != before.len() {
            return None;
        }
        let mut pairs = Vec::new();
        for (&x, &a) in before.iter().zip(after) {
            if x == a {
                continue;
            }
            let ins = batch.inserted.get(&a)?;
            if batch.removed.get(&x) != Some(&false) || !ins.fresh || self.nodes.get(&x)?.parent.is_some() {
                return None;
            }
            pairs.push((x, a));
        }
        if pairs.is_empty() {
            return None;
        }
        let all = pairs.len() == before.len();
        let hp = self.host_id(p);
        let taken: IdSet<i32> = pairs.iter().map(|&(x, _)| self.host_id(x)).collect();
        let put: IdSet<usize> = pairs.iter().filter_map(|(_, a)| batch.inserted.get(a).map(|i| i.at)).collect();
        for &i in records {
            let theirs = match self.records.get(i)? {
                Record::Remove { p: rp, i: ri } => *rp == hp && taken.contains(ri),
                // (Emptied, `replaceChildren()`: when every child was replaced.)
                Record::Text { i: ti, x, t: None } => *ti == hp && x.is_empty() && all,
                Record::Insert { p: rp, .. } => *rp == hp && put.contains(&i),
                _ => false,
            };
            if !theirs {
                return None;
            }
        }
        Some(pairs)
    }


    /// Whether `a`, put in the page this turn and sent at most in its own `insert` record, is `x`, sent, in shape: the
    /// same tags and as many children, all the way down, nothing that holds more than its attributes say, no field's
    /// value or checkedness. When it is, the records that make the host's `x` `a` (the texts and attributes that differ)
    /// are put in `out` and the nodes paired, node for node, in `nodes`; when not, neither changes.
    fn compare(&self, x: i32, a: i32, out: &mut Vec<Record>, nodes: &mut Vec<(i32, i32)>) -> bool {
        let Some(dom) = self.dom.as_ref() else { return false };
        let fields = !dom.values.is_empty() || !dom.checked.is_empty();
        let (written, paired) = (out.len(), nodes.len());
        let mut stack = vec![(x, a)];
        while let Some((x, a)) = stack.pop() {
            let (Some(xn), Some(an)) = (self.nodes.get(&x), self.nodes.get(&a)) else { return undo(out, nodes, written, paired) };
            // (`a`'s nodes were all fresh when it was put in the page, `Inserted::fresh`; written at once, they are
            // `Own` since, under their own ids, in a record that is dropped when they are matched.)
            let i = match xn.alias {
                Alias::Own => x,
                Alias::Took(h) => h,
                Alias::Fresh | Alias::Gave => return undo(out, nodes, written, paired),
            };
            if !matches!(an.alias, Alias::Fresh | Alias::Own)
                || xn.tag != an.tag
                || xn.children.len() != an.children.len()
                || xn.tag.as_deref().is_some_and(|t| t.starts_with('#') || HOLDS_MORE.iter().any(|h| h.eq_ignore_ascii_case(t)))
                || (fields && (dom.values.contains_key(&x) || dom.values.contains_key(&a) || dom.checked.contains_key(&x) || dom.checked.contains_key(&a)))
            {
                return undo(out, nodes, written, paired);
            }
            if xn.tag.is_none() {
                if xn.text != an.text {
                    out.push(Record::Data { i, x: an.text.clone().unwrap_or_default() });
                }
            } else {
                for (k, v) in &an.attrs {
                    if xn.attrs.iter().find(|(k2, _)| k2 == k).map(|(_, v2)| v2) != Some(v) {
                        out.push(Record::Attr { i, n: k.clone(), v: Some(v.clone()) });
                    }
                }
                for (k, _) in &xn.attrs {
                    if !an.attrs.iter().any(|(k2, _)| k2 == k) {
                        out.push(Record::Attr { i, n: k.clone(), v: None });
                    }
                }
            }
            nodes.push((x, a));
            stack.extend(xn.children.iter().copied().zip(an.children.iter().copied()));
        }
        true
    }

    /// Each pair's new node known to the host by the id the old one had; the old one left without (sent again with a
    /// new one, should the logic put it back).
    fn give_ids(&mut self, nodes: &[(i32, i32)]) {
        for &(x, a) in nodes {
            let Some(xn) = self.nodes.get_mut(&x) else { continue };
            let h = match xn.alias {
                Alias::Took(h) => h,
                _ => x,
            };
            xn.alias = Alias::Gave;
            if let Some(an) = self.nodes.get_mut(&a) {
                an.alias = if h == a { Alias::Own } else { Alias::Took(h) };
            }
            if h == a {
                self.took.remove(&h);
            } else {
                self.took.insert(h, a);
            }
        }
    }
}

/// `compare`'s answer when the subtrees differ in shape: what it put taken back.
fn undo(out: &mut Vec<Record>, nodes: &mut Vec<(i32, i32)>, written: usize, paired: usize) -> bool {
    out.truncate(written);
    nodes.truncate(paired);
    false
}
