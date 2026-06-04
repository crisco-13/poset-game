use std::collections::{HashMap, HashSet};

use petgraph::{
    graph::{NodeIndex, UnGraph},
    unionfind::UnionFind,
};
use thiserror::Error;

use crate::{
    board::{BoardEvaluation, GameBoard, Position},
    game::{CollectionParseError, GameState, Player, PlayerRole},
};

#[derive(Debug, Error)]
pub enum ExplicitSetsError {
    #[error(
        "Failed to create new ExplicitSets because not all positions of {0} are contained in the board"
    )]
    SetNotSubsetOfPoset(WinningSet),
}

/// A struct that evaluates the ownership of winning sets by storing all the sets.
#[derive(Debug, Clone)]
pub struct ExplicitSets {
    winning_sets: WinningSetList,
}

impl ExplicitSets {
    /// Creates a new `ExplicitSets` collection from a [`WinningSetList`] that is compatible
    /// with a given [`GameBoard`].
    pub fn new(winning_sets: WinningSetList, board: &GameBoard) -> Result<Self, ExplicitSetsError> {
        // assert all winning sets are subsets of the poset
        if let Some(set) = winning_sets
            .0
            .iter()
            .find(|s| !board.poset().contains_all_elements(s.positions()))
        {
            return Err(ExplicitSetsError::SetNotSubsetOfPoset(set.clone()));
        }

        Ok(Self { winning_sets })
    }

    fn get_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.winning_sets.get_set(id)
    }
}

#[derive(Debug, Clone)]
pub struct ExplicitSetsState {
    discarded_sets: HashSet<WinningSetId>,
}

impl ExplicitSetsState {
    /// Returns an iterator over the ids of the sets that can still be claimed and contain
    /// a given position.
    fn achievable_set_ids_containing(
        &self,
        pos: &Position,
        winning_sets: &WinningSetList,
    ) -> impl Iterator<Item = WinningSetId> {
        winning_sets
            .set_ids_containing(pos)
            .filter(|id| !self.is_set_discarded(id))
    }

    fn is_set_discarded(&self, set_id: &WinningSetId) -> bool {
        self.discarded_sets.contains(set_id)
    }
}

impl PatternEvaluator for ExplicitSets {
    type State = ExplicitSetsState;

    fn evaluate(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &Self::State,
    ) -> BoardEvaluation {
        // handle case where no sets can be claimed
        if state.discarded_sets.len() == self.winning_sets.len() {
            BoardEvaluation::NoSetsRemain
        } else {
            match player.role() {
                PlayerRole::Maker | PlayerRole::Avoider => {
                    if state
                        .achievable_set_ids_containing(&pos, &self.winning_sets)
                        .any(|id| {
                            self.get_set(&id)
                                .expect(
                                    "id must be valid because it originated from this collection",
                                )
                                .owner(claimed_pos)
                                .is_some_and(|pl| pl == player)
                        })
                    {
                        BoardEvaluation::SetCompleted { owner: player }
                    } else {
                        BoardEvaluation::Ongoing
                    }
                }
                _ => BoardEvaluation::Ongoing,
            }
        }
    }

    fn update_state(
        &self,
        pos: Position,
        _player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &mut ExplicitSetsState,
    ) {
        let sets_to_discard: Vec<WinningSetId> = state
            .achievable_set_ids_containing(&pos, &self.winning_sets)
            .filter(|id| {
                !self
                    .get_set(id)
                    .expect("id must be valid because it originated from this collection")
                    .is_achievable(claimed_pos)
            })
            .collect();

        for id in sets_to_discard {
            state.discarded_sets.insert(id);
        }
    }

    fn init_state(&self) -> Self::State {
        ExplicitSetsState {
            discarded_sets: HashSet::new(),
        }
    }
}

/// A collection of winning configurations, each represented as a [`WinningSet`].
///
/// All of the winning sets in the collection should be non-empty, and the collection
/// should have at least one winning set.
///
/// Each set in the list is assigned an implicit [`WinningSetId`] (its index in the
/// collection). The order of sets is stable but otherwise semantically irrelevant.
#[derive(Debug, Clone)]
pub(crate) struct WinningSetList(Vec<WinningSet>);

impl WinningSetList {
    pub(crate) fn as_vec(&self) -> &Vec<WinningSet> {
        &self.0
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn get_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.0.get(id.0)
    }

    pub(crate) fn set_ids(&self) -> impl Iterator<Item = WinningSetId> {
        (0..self.len()).map(WinningSetId)
    }

    fn set_ids_containing(&self, pos: &Position) -> impl Iterator<Item = WinningSetId> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, set)| set.contains_pos(pos))
            .map(|(i, _)| i.into())
    }
}

impl TryFrom<Vec<WinningSet>> for WinningSetList {
    type Error = CollectionParseError;

    fn try_from(value: Vec<WinningSet>) -> Result<Self, Self::Error> {
        if value.is_empty() {
            Err(Self::Error::EmptyCollection {
                collection_name: String::from("WinningSetList"),
            })
        } else {
            Ok(Self(value))
        }
    }
}

/// A set of positions that triggers a winning criteria when it is claimed.
///
/// A winning set cannot be empty.
#[derive(Debug, Clone)]
pub struct WinningSet(HashSet<Position>);

impl WinningSet {
    /// Returns the `WinningSet` as a `HashSet<Position>`.
    pub fn as_set(&self) -> &HashSet<Position> {
        &self.0
    }

    /// Returns and iterator over the [`Position`]s of a `WinningSet`.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.0.iter()
    }

    fn contains_pos(&self, pos: &Position) -> bool {
        self.0.contains(pos)
    }

    /// Checks if a `WinningSet` can be claimed by some player.
    fn is_achievable(&self, claimed_pos: &HashMap<Position, Player>) -> bool {
        let mut owners = self.0.iter().filter_map(|pos| claimed_pos.get(pos));
        let Some(first) = owners.next() else {
            return true;
        };
        match first.role() {
            PlayerRole::Maker | PlayerRole::Avoider => owners.all(|pl| pl == first),
            PlayerRole::Breaker | PlayerRole::Enforcer => false,
        }
    }

    /// Returns the player that has claimed all the positions of a `WinningSet` if there is one.
    fn owner(&self, claimed_pos: &HashMap<Position, Player>) -> Option<Player> {
        let mut potential_owners = self.0.iter().map(|pos| claimed_pos.get(pos));

        let first = potential_owners
            .next()
            .expect("iterator should not be empty because winning set should not be empty");

        match first {
            Some(player) => match player.role() {
                PlayerRole::Maker | PlayerRole::Avoider => {
                    if potential_owners.all(|o| o == Some(player)) {
                        Some(*player)
                    } else {
                        None
                    }
                }
                PlayerRole::Breaker | PlayerRole::Enforcer => None,
            },
            None => None,
        }
    }
}

impl TryFrom<HashSet<Position>> for WinningSet {
    type Error = CollectionParseError;

    fn try_from(value: HashSet<Position>) -> Result<Self, Self::Error> {
        if value.is_empty() {
            Err(Self::Error::EmptyCollection {
                collection_name: String::from("WinningSet"),
            })
        } else {
            Ok(Self(value))
        }
    }
}

impl std::fmt::Display for WinningSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Set with positions: {{")?;
        let mut first = true;
        for pos in self.positions() {
            if !first {
                write!(f, ", ")?;
            }
            first = false;
            write!(f, "{}", pos)?;
        }
        write!(f, "}}")
    }
}

/// A helper struct to keep track of the `WinningSetList` in a `GameRules` configuration.
///
/// These ids assume that the corresponding `WinningSetList` struct is not modified after
/// creation, and are only valid for the lifetime of that struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WinningSetId(usize);

impl From<usize> for WinningSetId {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

#[derive(Debug, Error)]
pub enum FixedConnectionError {
    #[error("player {0} has fewer than 2 terminal nodes")]
    NotEnoughTerminalNodes(Player),
    #[error("terminal position {0} appears multiple times for the same player")]
    DuplicateTerminalInPlayer(Position, Player),
    #[error("terminal position {0} is assigned to more than one player")]
    DuplicateTerminalAcrossPlayers(Position),
    #[error("terminal position {0} already exists as a board position")]
    TerminalOverlapsBoard(Position),
    #[error("edge ({0}, {1}) references a position not in the graph")]
    InvalidEdge(Position, Position),
    #[error("the connection graph is not connected")]
    DisconnectedGraph,
}

/// A struct that evaluates the ownership of a winning set via a connection of fixed virtual
/// positions.
#[derive(Debug, Clone)]
pub struct FixedConnection {
    graph: UnGraph<Position, ()>,
    node_indices: HashMap<Position, NodeIndex>,
    terminal_nodes: HashMap<Player, HashSet<Position>>,
}

impl FixedConnection {
    /// Creates a new `FixedConnection` that is compatible with a given [`GameBoard`].
    ///
    /// # Arguments
    ///
    /// * `terminal_nodes` - Virtual [`Position`]s (they must **not** belong to the board)
    ///   associated with each player. Every player must have at least two terminal nodes.
    /// * `edges` - Pairs of [`Position`]s representing neighbor relations. Every position
    ///   mentioned in an edge must appear either in the board or in one of the terminal lists.
    /// * `board` - The game board. Its positions are automatically included in the connection
    ///   graph.
    ///
    /// # Errors
    ///
    /// Returns an error if any of the validation rules are violated.
    pub fn new(
        terminal_nodes: HashMap<Player, HashSet<Position>>,
        edges: impl IntoIterator<Item = (Position, Position)>,
        board: &GameBoard,
    ) -> Result<Self, FixedConnectionError> {
        for (player, nodes) in &terminal_nodes {
            if nodes.len() < 2 {
                return Err(FixedConnectionError::NotEnoughTerminalNodes(*player));
            }
        }

        for (player, nodes) in &terminal_nodes {
            let mut seen = HashSet::new();
            for pos in nodes {
                if !seen.insert(*pos) {
                    return Err(FixedConnectionError::DuplicateTerminalInPlayer(
                        *pos, *player,
                    ));
                }
            }
        }

        for pos in terminal_nodes.values().flat_map(|v| v.iter()) {
            if board.contains_position(pos) {
                return Err(FixedConnectionError::TerminalOverlapsBoard(*pos));
            }
        }

        let mut all_terminals = HashSet::new();
        for pos in terminal_nodes.values().flat_map(|v| v.iter()) {
            if !all_terminals.insert(*pos) {
                return Err(FixedConnectionError::DuplicateTerminalAcrossPlayers(*pos));
            }
        }

        let mut graph = UnGraph::<Position, ()>::new_undirected();
        let mut node_indices = HashMap::new();

        for pos in board.poset().elements() {
            let idx = graph.add_node(*pos);
            node_indices.insert(*pos, idx);
        }

        for pos in &all_terminals {
            let idx = graph.add_node(*pos);
            node_indices.insert(*pos, idx);
        }

        for (a, b) in edges {
            let idx_a = node_indices
                .get(&a)
                .ok_or(FixedConnectionError::InvalidEdge(a, b))?;
            let idx_b = node_indices
                .get(&b)
                .ok_or(FixedConnectionError::InvalidEdge(a, b))?;
            graph.add_edge(*idx_a, *idx_b, ());
        }

        if petgraph::algo::connected_components(&graph) != 1 {
            return Err(FixedConnectionError::DisconnectedGraph);
        }

        Ok(FixedConnection {
            graph,
            node_indices,
            terminal_nodes,
        })
    }

    /// Returns the number of positions including those in the `GameBoard` and the virtual
    /// positions associated to the terminal nodes.
    fn total_node_count(&self) -> usize {
        self.graph.node_count()
    }

    /// Returns the number of terminal nodes between all players.
    fn terminal_node_count(&self) -> usize {
        self.terminal_nodes.values().fold(0, |acc, v| acc + v.len())
    }

    /// Returns the number of positions of the associated `GameBoard`.
    fn board_position_count(&self) -> usize {
        self.total_node_count()
            .saturating_sub(self.terminal_node_count())
    }

    fn get_node_index(&self, pos: &Position) -> &NodeIndex {
        self.node_indices.get(pos).unwrap()
    }

    fn get_pos(&self, idx: NodeIndex) -> &Position {
        self.graph.node_weight(idx).unwrap()
    }

    fn pos_neighbors(&self, pos: &Position) -> impl Iterator<Item = NodeIndex> {
        let node = self.get_node_index(pos);
        self.graph.neighbors(*node)
    }

    /// Returns an iterator over the terminal sets associated to a player.
    ///
    /// **Panics** if the player has no associated terminal sets.
    fn terminal_nodes_of(&self, player: &Player) -> &HashSet<Position> {
        self.terminal_nodes.get(player).unwrap()
    }
}

#[derive(Debug, Clone)]
pub struct FixedConnectionState {
    union_finds: HashMap<Player, UnionFind<NodeIndex>>,
}

impl FixedConnectionState {
    /// Returns the union find associated to a player.
    ///
    /// **Panics** if the player has no associated union find.
    fn player_union_find(&self, player: &Player) -> &UnionFind<NodeIndex> {
        self.union_finds.get(player).unwrap()
    }

    /// Returns the mutable union find associated to a player.
    ///
    /// **Panics** if the player has no associated union find.
    fn player_union_find_mut(&mut self, player: &Player) -> &mut UnionFind<NodeIndex> {
        self.union_finds.get_mut(player).unwrap()
    }
}

impl PatternEvaluator for FixedConnection {
    type State = FixedConnectionState;

    fn evaluate(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &Self::State,
    ) -> BoardEvaluation {
        if claimed_pos.len() == self.board_position_count() {
            return BoardEvaluation::NoSetsRemain;
        }

        if !self.terminal_nodes.contains_key(&player) {
            return BoardEvaluation::Ongoing;
        }

        let union_find = state.player_union_find(&player);

        let n_idx = *self.get_node_index(&pos);
        let pos_rep = union_find.find(n_idx);

        if self
            .terminal_nodes_of(&player)
            .iter()
            .map(|pos| *self.get_node_index(pos))
            .all(|n| union_find.equiv(pos_rep, n))
        {
            BoardEvaluation::SetCompleted { owner: player }
        } else {
            BoardEvaluation::Ongoing
        }
    }

    fn update_state(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &mut Self::State,
    ) {
        let union_find = state.player_union_find_mut(&player);

        for n_idx in self.pos_neighbors(&pos) {
            let n_pos = self.get_pos(n_idx);
            if claimed_pos.get(n_pos) == Some(&player)
                || self.terminal_nodes_of(&player).contains(n_pos)
            {
                union_find.union(*self.get_node_index(&pos), n_idx);
            }
        }
    }

    fn init_state(&self) -> Self::State {
        let mut union_finds = HashMap::new();

        for pl in self.terminal_nodes.keys() {
            let n_positions = self.total_node_count();
            let union_find = UnionFind::new(n_positions);

            union_finds.insert(*pl, union_find);
        }

        Self::State { union_finds }
    }
}

/// A trait to evaluate the ownership of a game's winning sets.
///
/// A winning set is any configuration of `Position`s in a `GameBoard` that triggers a
/// winning criteria when it is claimed. A `PatternEvaluator` checks for claims of ownership
/// of a winning set.
pub trait PatternEvaluator: Clone {
    type State: Clone;

    fn evaluate(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &Self::State,
    ) -> BoardEvaluation;

    fn update_state(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &mut Self::State,
    );

    fn init_state(&self) -> Self::State;
}
