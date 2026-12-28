//! What a page kept for its changes holds by element, or by node: a place in a list for each, where a hash table took
//! 17 to 41 bytes a place and two to four places an element (557 KB a table for the 20,000 of a long article, and there
//! were eight). An element's identifier is its place in the page's arena, so the lists are as long as it.

use std::marker::PhantomData;

/// A value for some of the elements.
#[derive(Clone, Debug)]
pub struct ByElement<T> {
    at: Vec<Option<T>>,
    len: usize,
    /// Those given a value since `take_given`.
    given: Vec<usize>,
}

impl<T> Default for ByElement<T> {
    fn default() -> Self {
        ByElement { at: Vec::new(), len: 0, given: Vec::new() }
    }
}

impl<T> ByElement<T> {
    pub fn get(&self, key: &usize) -> Option<&T> {
        self.at.get(*key)?.as_ref()
    }

    pub fn get_mut(&mut self, key: &usize) -> Option<&mut T> {
        self.at.get_mut(*key)?.as_mut()
    }

    pub fn contains_key(&self, key: &usize) -> bool {
        self.get(key).is_some()
    }

    pub fn insert(&mut self, key: usize, value: T) -> Option<T> {
        if self.at.len() <= key {
            self.at.resize_with(key + 1, || None);
        }
        let before = self.at[key].replace(value);
        if before.is_none() {
            self.len += 1;
            self.given.push(key);
        }
        before
    }

    pub fn remove(&mut self, key: &usize) -> Option<T> {
        let gone = self.at.get_mut(*key)?.take();
        self.len -= gone.is_some() as usize;
        gone
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.at.iter().enumerate().filter_map(|(key, value)| Some((key, value.as_ref()?)))
    }

    pub fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter().map(|(key, _)| key)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.at.iter_mut().flatten()
    }

    /// Those given a value where they had none since this was last asked (some more than once; some without one now).
    pub fn take_given(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.given)
    }

    /// The room it does not use given back.
    pub fn shrink_to_fit(&mut self) {
        let end = self.at.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        self.at.truncate(end);
        self.at.shrink_to_fit();
    }
}

/// A number under `u32::MAX`, kept in four bytes.
pub trait Small: Copy {
    fn kept(self) -> u32;
    fn of(kept: u32) -> Self;
}

impl Small for usize {
    fn kept(self) -> u32 {
        // (A page has no such number of nodes: one more than `u32::MAX - 1` of them take 800 GB.)
        assert!(self < u32::MAX as usize, "a number past what a page's lists hold");
        self as u32
    }
    fn of(kept: u32) -> usize {
        kept as usize
    }
}

impl Small for u32 {
    fn kept(self) -> u32 {
        self.min(u32::MAX - 1)
    }
    fn of(kept: u32) -> u32 {
        kept
    }
}

/// A number for some of the elements (or nodes): the node an element became, the element a node is of.
#[derive(Clone, Debug)]
pub struct NumberOf<V> {
    /// The number from 1, 0 without one.
    at: Vec<u32>,
    len: usize,
    of: PhantomData<V>,
}

impl<V> Default for NumberOf<V> {
    fn default() -> Self {
        NumberOf { at: Vec::new(), len: 0, of: PhantomData }
    }
}

impl<V: Small> NumberOf<V> {
    pub fn get(&self, key: &usize) -> Option<V> {
        self.at.get(*key)?.checked_sub(1).map(V::of)
    }

    /// The number of one that has one.
    #[track_caller]
    pub fn of(&self, key: usize) -> V {
        self.get(&key).expect("an element, or a node, that has its number")
    }

    pub fn contains_key(&self, key: &usize) -> bool {
        self.at.get(*key).is_some_and(|&n| n != 0)
    }

    pub fn insert(&mut self, key: usize, value: V) -> Option<V> {
        if self.at.len() <= key {
            self.at.resize(key + 1, 0);
        }
        let before = std::mem::replace(&mut self.at[key], value.kept() + 1);
        self.len += (before == 0) as usize;
        before.checked_sub(1).map(V::of)
    }

    pub fn remove(&mut self, key: &usize) -> Option<V> {
        let gone = std::mem::take(self.at.get_mut(*key)?);
        self.len -= (gone != 0) as usize;
        gone.checked_sub(1).map(V::of)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, V)> + '_ {
        self.at.iter().enumerate().filter_map(|(key, n)| Some((key, V::of(n.checked_sub(1)?))))
    }

    pub fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter().map(|(key, _)| key)
    }

    pub fn shrink_to_fit(&mut self) {
        let end = self.at.iter().rposition(|&n| n != 0).map_or(0, |last| last + 1);
        self.at.truncate(end);
        self.at.shrink_to_fit();
    }
}

impl<V: Small> FromIterator<(usize, V)> for NumberOf<V> {
    fn from_iter<I: IntoIterator<Item = (usize, V)>>(items: I) -> Self {
        let mut all = NumberOf::default();
        for (key, value) in items {
            all.insert(key, value);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The same answers as a hash map's, whatever comes and goes.
    #[test]
    fn they_answer_as_a_hash_map() {
        let (mut values, mut numbers, mut map) = (ByElement::<String>::default(), NumberOf::<usize>::default(), HashMap::<usize, usize>::new());
        let mut seed = 1u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for step in 0..4000 {
            let (key, value) = (next(90) as usize, next(7) as usize);
            if next(3) == 0 {
                let gone = map.remove(&key);
                assert_eq!(numbers.remove(&key), gone);
                assert_eq!(values.remove(&key), gone.map(|n| n.to_string()));
            } else {
                let before = map.insert(key, value);
                assert_eq!(numbers.insert(key, value), before);
                assert_eq!(values.insert(key, value.to_string()), before.map(|n| n.to_string()));
            }
            if step % 500 == 0 {
                numbers.shrink_to_fit();
                values.shrink_to_fit();
            }
            assert_eq!((numbers.len(), values.len(), numbers.is_empty()), (map.len(), map.len(), map.is_empty()));
            let probe = next(200) as usize;
            assert_eq!(numbers.get(&probe), map.get(&probe).copied());
            assert_eq!(numbers.contains_key(&probe), map.contains_key(&probe));
            assert_eq!(values.get(&probe).cloned(), map.get(&probe).map(|n| n.to_string()));
            assert_eq!(values.contains_key(&probe), map.contains_key(&probe));
        }
        let mut sorted: Vec<(usize, usize)> = map.into_iter().collect();
        sorted.sort();
        assert_eq!(numbers.iter().collect::<Vec<_>>(), sorted);
        assert_eq!(values.iter().map(|(k, v)| (k, v.parse().unwrap())).collect::<Vec<_>>(), sorted);
        assert_eq!(numbers.iter().collect::<NumberOf<usize>>().keys().collect::<Vec<_>>(), values.keys().collect::<Vec<_>>());
    }

    #[test]
    fn those_given_a_value_are_told_once() {
        let mut values = ByElement::default();
        values.insert(4, 'a');
        values.insert(4, 'b');
        values.insert(1, 'c');
        assert_eq!(values.take_given(), [4, 1]);
        values.insert(4, 'd');
        values.remove(&1);
        values.insert(1, 'e');
        assert_eq!(values.take_given(), [1]);
        assert!(values.take_given().is_empty());
    }
}
