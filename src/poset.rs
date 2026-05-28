use std::{collections::HashMap, hash::Hash};

use petgraph::{graph::NodeIndex, prelude::DiGraph};

/// A [partially ordered set](https://en.wikipedia.org/wiki/Partially_ordered_set) (poset)
/// represented as the [transitive reduction](https://en.wikipedia.org/wiki/Transitive_reduction)
/// of its associated [directed acyclic graph](https://en.wikipedia.org/wiki/Directed_acyclic_graph) (DAG).
///
/// This struct maintains a poset via its cover relation, storing the covering graph
/// where an edge from `a` to `b` indicates that `a` is covered by `b` (i.e., `b > a` and
/// there is no element `c` such that `b > c > a`).
///
/// # Implementation Details
///
/// The poset uses a dual representation:
/// - `cover_graph`: A directed graph storing the cover relation topology.
/// - `node_indices`: A hash map for O(1) lookups of element positions in the graph.
///
/// # Generic Parameters
///
/// - `T`: The type of elements in the poset. Must be `Eq`, `Hash`, and `Clone` to support
///   hashing and duplicate detection.
///
/// # Safety
///
/// The poset only checks for debug builds that the cover graph forms a valid poset structure
/// (i.e., that it is acyclic and that it is transitively reduced). Callers constructing
/// a poset from raw cover relations must ensure these invariants hold, or methods may
/// produce unexpected results.
#[derive(Debug, Clone)]
pub struct Poset<T: Eq + Hash + Clone> {
    cover_graph: DiGraph<T, ()>,
    node_indices: HashMap<T, NodeIndex>,
}

impl<T: Eq + Hash + Clone> Poset<T> {
    /// Creates an empty `Poset` with no elements or cover relations.
    pub fn new() -> Self {
        Self {
            cover_graph: DiGraph::new(),
            node_indices: HashMap::new(),
        }
    }

    /// Returns the graph index of an element, if it exists in the poset.
    fn get_index(&self, element: &T) -> Option<NodeIndex> {
        self.node_indices.get(element).copied()
    }

    /// Returns a reference to the element at a given graph index, if it exists.
    fn get_element(&self, element_idx: &NodeIndex) -> Option<&T> {
        self.cover_graph.node_weight(*element_idx)
    }

    /// Adds an element to the poset and returns its index, or returns its existing index
    /// if already present.
    ///
    /// If the element is not already in the poset, it is added as an isolated node.
    /// If the element already exists, its existing index is returned without modification.
    pub fn add_element(&mut self, a: T) -> NodeIndex {
        if let Some(a_idx) = self.get_index(&a) {
            a_idx
        } else {
            let a_idx = self.cover_graph.add_node(a.clone());
            self.node_indices.insert(a, a_idx);
            a_idx
        }
    }

    /// Adds a cover relation without validation.
    ///
    /// Adds an edge from `a` to `b` in the cover graph, indicating that `b` covers `a`.
    /// Both elements are added to the poset if not already present.
    ///
    /// # Safety
    ///
    /// This method does not validate:
    /// - That the resulting graph remains acyclic (no circular dependencies).
    /// - That the resulting graph remains transitively reduced.
    ///
    /// Callers must ensure these invariants hold, or the poset may become malformed
    /// and other methods may produce incorrect results.
    fn add_cover_unchecked(&mut self, a: T, b: T) {
        let a_idx = self.add_element(a);
        let b_idx = self.add_element(b);
        self.cover_graph.add_edge(a_idx, b_idx, ());
    }

    /// Removes an element and all its adjacent cover relations from the poset.
    ///
    /// Returns `true` if the element was found and removed, `false` if it did not exist.
    pub fn remove_element(&mut self, a: &T) -> bool {
        if let Some(idx) = self.get_index(a) {
            self.cover_graph.remove_node(idx);
            self.node_indices.remove(a);
            true
        } else {
            false
        }
    }

    /// Creates an empty `Poset` with pre-allocated capacity for elements and cover relations.
    ///
    /// This is useful for performance when the final size of the poset is known in advance,
    /// as it reduces reallocations during construction.
    pub fn with_capacity(n_elements: usize, n_covers: usize) -> Self {
        let cover_graph = DiGraph::with_capacity(n_elements, n_covers);
        let node_indices = HashMap::with_capacity(n_elements);

        Self {
            cover_graph,
            node_indices,
        }
    }

    /// Creates a poset from an iterator of cover relation pairs.
    /// Each pair `(a, b)` represents a cover relation where `b` covers `a`.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the resulting poset is invalid. In release builds,
    /// no validation is performed.
    ///
    /// # Safety
    ///
    /// Callers in release builds must ensure that the cover relations form a valid poset:
    ///
    /// - The cover graph must be acyclic.
    /// - The cover graph must be transitively reduced.
    ///
    /// If these invariants are violated in release builds, the poset may be malformed
    /// and methods may produce unexpected results.
    ///
    /// Use [`Poset::is_valid`] for explicit validation in release builds.
    pub fn from_covers(iterator: impl IntoIterator<Item = (T, T)>) -> Self {
        let poset = iterator.into_iter().fold(Self::new(), |mut poset, (a, b)| {
            poset.add_cover_unchecked(a, b);
            poset
        });
        debug_assert!(
            poset.is_valid(),
            "Invalid poset structure created from covers"
        );
        poset
    }

    /// Creates a poset from an iterator of isolated elements.
    ///
    /// The resulting poset contains all elements with no cover relations.
    pub fn from_elements(iterator: impl IntoIterator<Item = T>) -> Self {
        iterator.into_iter().fold(Self::new(), |mut poset, e| {
            poset.add_element(e);
            poset
        })
    }

    /// Checks where the poset is the empty poset.
    pub fn is_empty(&self) -> bool {
        self.node_indices.is_empty()
    }

    /// Checks whether the poset is valid.
    ///
    /// A valid poset must satisfy:
    /// - The cover graph is acyclic (no circular dependencies).
    /// - The cover graph is transitively reduced (no redundant paths).
    ///
    /// Returns `true` if the poset is valid, `false` otherwise.
    pub fn is_valid(&self) -> bool {
        if !self.is_acyclic() {
            return false;
        }
        self.is_transitively_reduced()
    }

    /// Checks whether the cover graph is acyclic.
    fn is_acyclic(&self) -> bool {
        use petgraph::algo::is_cyclic_directed;
        !is_cyclic_directed(&self.cover_graph)
    }

    /// Checks whether the cover graph is transitively reduced.
    ///
    /// A DAG is transitively reduced if an edge from `a` to `b` is the only path from
    /// `a` to `b`.
    fn is_transitively_reduced(&self) -> bool {
        use petgraph::algo::has_path_connecting;
        for a_idx in self.cover_graph.node_indices() {
            for b_idx in self.cover_graph.neighbors(a_idx) {
                for c_idx in self.cover_graph.neighbors(a_idx) {
                    if c_idx == b_idx {
                        continue;
                    }
                    if has_path_connecting(&self.cover_graph, c_idx, b_idx, None) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Checks whether an element is in the poset.
    ///
    /// Returns `true` if the element is in the poset, `false` otherwise.
    pub fn contains_element(&self, element: &T) -> bool {
        self.node_indices.contains_key(element)
    }

    /// Checks whether all elements in the given iterator are in the poset.
    ///
    /// Returns `true` if all elements are in the poset, `false` if any are missing.
    ///
    /// This method short-circuits: it returns `false` as soon as it encounters
    /// an element not in the poset, without checking the remaining elements.
    pub fn contains_all_elements<'a>(&self, elements: impl IntoIterator<Item = &'a T>) -> bool
    where
        T: 'a,
    {
        elements.into_iter().all(|e| self.contains_element(e))
    }

    /// Returns an iterator over the minimal elements of the poset.
    ///
    /// A minimal element has no incoming edges in the cover graph (no predecessors).
    pub fn minimal_elements(&self) -> impl Iterator<Item = &T> {
        self.cover_graph.node_indices().filter_map(move |idx| {
            if self
                .cover_graph
                .neighbors_directed(idx, petgraph::Direction::Incoming)
                .next()
                .is_none()
            {
                self.get_element(&idx)
            } else {
                None
            }
        })
    }

    /// Returns an iterator over the set of elements covered by a given element.
    ///
    /// Specifically, returns all elements `b` such that `element` covers `b`.
    /// This represents the immediate predecesors of the element in the cover graph.
    ///
    /// Returns `Some(Vec<&T>)` containing all covered elements if the element exists,
    /// `None` if the element is not in the poset.
    pub fn covered_set(&self, element: &T) -> Option<impl Iterator<Item = &T>> {
        self.get_index(element).map(|element_idx| {
            self.cover_graph
                .neighbors_directed(element_idx, petgraph::Direction::Incoming)
                .filter_map(|idx| self.get_element(&idx))
        })
    }

    /// Returns an iterator over the set of elements that cover a given element.
    ///
    /// Specifically, returns all elements `b` such that `b` covers `element`.
    /// This represents the immediate succesors of the element in the cover graph.
    ///
    /// Returns `Some(Vec<&T>)` containing all cover elements if the element exists,
    /// `None` if the element is not in the poset.
    pub fn cover_set(&self, element: &T) -> Option<impl Iterator<Item = &T>> {
        self.get_index(element).map(|element_idx| {
            self.cover_graph
                .neighbors_directed(element_idx, petgraph::Direction::Outgoing)
                .filter_map(|idx| self.get_element(&idx))
        })
    }

    /// Returns an iterator over all elements in the poset.
    ///
    /// The order of elements is arbitrary and may change between invocations.
    pub fn elements(&self) -> impl Iterator<Item = &T> {
        self.node_indices.keys()
    }
}

impl<T: Eq + Hash + Clone> Default for Poset<T> {
    /// Creates an empty poset.
    ///
    /// Equivalent to [`Poset::new`].
    fn default() -> Self {
        Self::new()
    }
}
