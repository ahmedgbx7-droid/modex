//! Buffers reused between steps so that stepping does not allocate.

use crate::{solver, Contact};
use engine_core::Vec3;

/// A fixed-capacity list on the stack; extra pushes are dropped.
#[derive(Clone, Copy)]
pub(crate) struct List<T: Copy + Default, const N: usize> {
    items: [T; N],
    len: usize,
}

impl<T: Copy + Default, const N: usize> List<T, N> {
    pub fn new() -> Self {
        Self { items: [T::default(); N], len: 0 }
    }

    pub fn push(&mut self, item: T) {
        if self.len < N {
            self.items[self.len] = item;
            self.len += 1;
        }
    }
}

impl<T: Copy + Default, const N: usize> std::ops::Deref for List<T, N> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.items[..self.len]
    }
}

impl<T: Copy + Default, const N: usize> IntoIterator for List<T, N> {
    type Item = T;
    type IntoIter = std::iter::Take<std::array::IntoIter<T, N>>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter().take(self.len)
    }
}

#[derive(Default)]
pub(crate) struct Scratch {
    pub boxes: Vec<(usize, Vec3, Vec3)>,
    pub planes: Vec<usize>,
    pub pairs: Vec<(usize, usize)>,
    pub contacts: Vec<Contact>,
    pub parent: Vec<usize>,
    pub awake: Vec<bool>,
    pub rows: Vec<solver::Row>,
    pub kept: Vec<solver::Cached>,
    pub vel: Vec<solver::Velocity>,
    /// Row ranges that share no dynamic body.
    pub chunks: Vec<(usize, usize)>,
}
