//! The host's ids of the DOM's nodes, both ways. The page's own nodes have the host's (0 and up) and the ones script
//! made count down from -1: both are nearly dense, and kept in plain lists, a few bytes a node. (Two hash maps held
//! 34 bytes for each of a table's slots, over a megabyte for a page of twenty thousand nodes.)

use super::{Id, NONE};
use std::collections::HashMap;

/// No host id.
const UNSEEN: i64 = i64::MIN;
/// An id further than this past the end of its list is kept in `far`, not in a list grown to it.
const GAP: usize = 4096;

#[derive(Default)]
pub struct HostIds {
    /// By node.
    hosts: Vec<i64>,
    /// The nodes of the ids 0, 1, 2…
    page: Vec<Id>,
    /// The nodes of the ids -1, -2, -3…
    script: Vec<Id>,
    far: HashMap<i64, Id>,
}

impl HostIds {
    pub fn host(&self, id: Id) -> Option<i64> {
        self.hosts.get(id as usize).copied().filter(|&h| h != UNSEEN)
    }

    pub fn node(&self, host: i64) -> Id {
        let (list, at) = if host >= 0 { (&self.page, host as u64) } else { (&self.script, !host as u64) };
        match list.get(at as usize) {
            Some(&id) if id != NONE => id,
            _ if self.far.is_empty() => NONE,
            _ => self.far.get(&host).copied().unwrap_or(NONE),
        }
    }

    /// `id` is the host's `host` from now on, in place of the id it had.
    pub fn set(&mut self, id: Id, host: i64) {
        self.remove(id);
        let at = id as usize;
        if at >= self.hosts.len() {
            self.hosts.resize(at + 1, UNSEEN);
        }
        self.hosts[at] = host;
        self.forget(host);
        let (list, at) = self.list(host);
        if at < list.len() {
            list[at] = id;
        } else if at <= list.len() + GAP {
            list.resize(at + 1, NONE);
            list[at] = id;
        } else {
            self.far.insert(host, id);
        }
    }

    pub fn remove(&mut self, id: Id) {
        if let Some(h) = self.host(id) {
            self.hosts[id as usize] = UNSEEN;
            self.forget(h);
        }
    }

    fn list(&mut self, host: i64) -> (&mut Vec<Id>, usize) {
        if host >= 0 { (&mut self.page, host as usize) } else { (&mut self.script, !host as usize) }
    }

    fn forget(&mut self, host: i64) {
        let (list, at) = self.list(host);
        if let Some(slot) = list.get_mut(at) {
            *slot = NONE;
        }
        self.far.remove(&host);
    }

    pub fn trim(&mut self) {
        super::shrink(&mut self.hosts);
        super::shrink(&mut self.page);
        super::shrink(&mut self.script);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_id_and_its_node_are_found_both_ways_wherever_the_id_is() {
        let mut ids = HostIds::default();
        let far = 1i64 << 40;
        for (id, host) in [(1, 0), (2, 5), (3, -1), (4, -7), (5, far), (6, -far), (7, i64::MAX)] {
            ids.set(id, host);
        }
        for (id, host) in [(1, 0), (2, 5), (3, -1), (4, -7), (5, far), (6, -far), (7, i64::MAX)] {
            assert_eq!((ids.host(id), ids.node(host)), (Some(host), id));
        }
        assert_eq!((ids.host(8), ids.node(3), ids.node(-2), ids.node(far + 1)), (None, NONE, NONE, NONE));
        // Another id for a node: the first finds nothing any more; an id given to another node is that one's.
        ids.set(2, 6);
        assert_eq!((ids.node(5), ids.node(6), ids.host(2)), (NONE, 2, Some(6)));
        ids.set(9, 6);
        assert_eq!(ids.node(6), 9);
        ids.remove(5);
        ids.remove(3);
        assert_eq!((ids.host(5), ids.node(far), ids.host(3), ids.node(-1)), (None, NONE, None, NONE));
        ids.trim();
        assert_eq!((ids.node(0), ids.host(1), ids.node(-7)), (1, Some(0), 4));
    }

    #[test]
    fn an_id_kept_apart_is_still_found_once_its_list_reached_it() {
        let mut ids = HostIds::default();
        ids.set(1, 10_000);
        for (n, h) in (0..9_000i64).step_by(3_000).chain([12_000]).enumerate() {
            ids.set(n as Id + 2, h);
        }
        assert_eq!((ids.node(10_000), ids.node(12_000)), (1, 5));
        ids.set(20, 10_000);
        assert_eq!(ids.node(10_000), 20);
    }
}
