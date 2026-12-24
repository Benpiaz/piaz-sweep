//! Data for the map: nested boxes whose area is the space they take.

use crate::analyze::Row;
use crate::guard::Guard;
use crate::scan::*;
use serde::Serialize;
use std::collections::{BinaryHeap, HashMap};

/// More boxes than this are too small to see and slow to draw.
const MAX_TILES: usize = 1400;
const MAX_DEPTH: u8 = 6;
/// A box has to be at least this fraction of the whole map.
const MIN_SHARE: u64 = 5000;

#[derive(Serialize)]
pub struct Tile {
    #[serde(flatten)]
    pub row: Row,
    /// Largest first. They may add up to less than `row.size`; the rest is too small to show.
    pub kids: Vec<Tile>,
}

struct Flat {
    row: Row,
    kids: Vec<usize>,
}

impl Scan {
    /// The boxes inside directory `id`. Splits the largest box first, so detail goes where the space is.
    pub fn map(&self, id: u32, g: &Guard) -> Option<Tile> {
        let node = self.nodes.get(id as usize)?;
        if node.flags & F_DELETED != 0 || self.is_gone(id) {
            return None;
        }
        let mut files: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, b) in self.big.iter().enumerate().filter(|(_, b)| !b.deleted) {
            files.entry(b.dir).or_default().push(i);
        }

        let floor = (self.fsize(id) / MIN_SHARE).max(1);
        let mut flat = vec![Flat { row: self.dir_row(id, g), kids: Vec::new() }];
        // (size, index in `flat`, directory, depth)
        let mut queue = BinaryHeap::from([(self.fsize(id), 0usize, id, 0u8)]);
        while let Some((_, at, dir, depth)) = queue.pop() {
            if flat.len() >= MAX_TILES {
                break;
            }
            for c in self.kids(dir) {
                let size = self.fsize(c);
                if size < floor || self.nodes[c as usize].flags & (F_DELETED | F_REPARSE) != 0 {
                    continue;
                }
                flat.push(Flat { row: self.dir_row(c, g), kids: Vec::new() });
                let new = flat.len() - 1;
                flat[at].kids.push(new);
                if depth + 1 < MAX_DEPTH {
                    queue.push((size, new, c, depth + 1));
                }
            }
            for &i in files.get(&dir).into_iter().flatten().filter(|&&i| self.big[i].size >= floor) {
                flat.push(Flat { row: self.big_row(&self.big[i], g), kids: Vec::new() });
                let new = flat.len() - 1;
                flat[at].kids.push(new);
            }
        }

        // Children always come after their parent, so building from the end nests them in one pass.
        let mut built: Vec<Option<Tile>> = Vec::new();
        built.resize_with(flat.len(), || None);
        for (i, f) in flat.into_iter().enumerate().rev() {
            let mut kids: Vec<Tile> = f.kids.iter().filter_map(|&k| built[k].take()).collect();
            kids.sort_unstable_by_key(|k| std::cmp::Reverse(k.row.size));
            built[i] = Some(Tile { row: f.row, kids });
        }
        built[0].take()
    }
}
