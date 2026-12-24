//! The host's ids of the DOM's nodes, both ways. The page's own nodes have the host's (0 and up) and the ones script
//! made count down from -1: both are nearly dense, and kept in lists, a few bytes a node. (Two hash maps held 34 bytes for
//! each of a table's slots, over a megabyte for a page of twenty thousand nodes.) An id is never given twice: the lists by id
//! are in blocks, and one with no node left goes. (A page left open makes nodes for days, and kept 4 bytes for each.)

use super::{Id, NONE};
use std::collections::HashMap;

/// No host id.
const UNSEEN: i64 = i64::MIN;
/// An id further than this past the end of its list is kept in `far`, not in a list grown to it.
const GAP: usize = 4096;

/// The ids of a block.
const BLOCK: usize = 512;

struct Block {
    nodes: [Id; BLOCK],
    /// How many of them are not NONE.
    here: usize,
}

/// Nodes by a number from 0.
#[derive(Default)]
struct Blocks(Vec<Option<Box<Block>>>);

impl Blocks {
    fn get(&self, at: usize) -> Id {
        self.0.get(at / BLOCK).and_then(Option::as_ref).map_or(NONE, |b| b.nodes[at % BLOCK])
    }

    /// Past which a number is not kept here.
    fn end(&self) -> usize {
        self.0.len() * BLOCK + GAP
    }

    fn set(&mut self, at: usize, id: Id) {
        if at / BLOCK >= self.0.len() {
            self.0.resize_with(at / BLOCK + 1, || None);
        }
        let block = self.0[at / BLOCK].get_or_insert_with(|| Box::new(Block { nodes: [NONE; BLOCK], here: 0 }));
        block.here += usize::from(block.nodes[at % BLOCK] == NONE);
        block.nodes[at % BLOCK] = id;
    }

    fn remove(&mut self, at: usize) {
        let Some(slot) = self.0.get_mut(at / BLOCK) else { return };
        let Some(block) = slot else { return };
        if std::mem::replace(&mut block.nodes[at % BLOCK], NONE) != NONE {
            block.here -= 1;
            if block.here == 0 {
                *slot = None;
            }
        }
    }
}

#[derive(Default)]
pub struct HostIds {
    /// By node.
    hosts: Vec<i64>,
    /// The nodes of the ids 0, 1, 2…
    page: Blocks,
    /// The nodes of the ids -1, -2, -3…
    script: Blocks,
    far: HashMap<i64, Id>,
}

impl HostIds {
    pub fn host(&self, id: Id) -> Option<i64> {
        self.hosts.get(id as usize).copied().filter(|&h| h != UNSEEN)
    }

    pub fn node(&self, host: i64) -> Id {
        let (list, at) = if host >= 0 { (&self.page, host as u64) } else { (&self.script, !host as u64) };
        match list.get(at as usize) {
            NONE if self.far.is_empty() => NONE,
            NONE => self.far.get(&host).copied().unwrap_or(NONE),
            id => id,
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
        if at <= list.end() {
            list.set(at, id);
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

    fn list(&mut self, host: i64) -> (&mut Blocks, usize) {
        if host >= 0 { (&mut self.page, host as usize) } else { (&mut self.script, !host as usize) }
    }

    fn forget(&mut self, host: i64) {
        let (list, at) = self.list(host);
        list.remove(at);
        self.far.remove(&host);
    }

    pub fn trim(&mut self) {
        super::shrink(&mut self.hosts);
        super::shrink(&mut self.page.0);
        super::shrink(&mut self.script.0);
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

    /// A page left open that makes nodes and lets go of them keeps the blocks of those it still has, not 4 bytes for each
    /// it ever made.
    #[test]
    fn the_ids_of_nodes_gone_take_no_room() {
        let mut ids = HostIds::default();
        let (made, kept_every) = (1_000_000i64, 100_000);
        for n in 1..=made {
            // (A node's place is given again, its host id never.)
            let id = if n % kept_every == 0 { (1000 + n / kept_every) as Id } else { (1 + n % 50) as Id };
            ids.set(id, -n);
        }
        let blocks = |b: &Blocks| b.0.iter().flatten().count();
        assert!(blocks(&ids.script) <= 12, "{} blocks for ten nodes kept and fifty at the end", blocks(&ids.script));
        assert!(ids.far.is_empty());
        for n in 1..=made / kept_every {
            assert_eq!(ids.node(-n * kept_every), (1000 + n) as Id);
        }
        assert_eq!((ids.node(-1), ids.node(1 - made), ids.host(1000 + 3)), (NONE, (1 + (made - 1) % 50) as Id, Some(-3 * kept_every)));
        for n in 1..=made / kept_every {
            ids.remove((1000 + n) as Id);
        }
        assert!(blocks(&ids.script) <= 2);
    }
}
