use std::collections::{HashMap, HashSet};

use petgraph::{
    graph::{NodeIndex, UnGraph},
    unionfind::UnionFind,
};
use thiserror::Error;

use crate::{
    game::{
        board::{BoardEvaluation, GameBoard, Position},
        rules::Player,
    },
    pattern::PatternEvaluator,
};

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
