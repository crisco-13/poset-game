//! Implements a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
//!
//! The game is played on a partially ordered set (poset) of positions. Players alternate
//! claiming positions that are “available” (all lesser positions in the poset must already
//! be claimed). The goal depends on the player role:
//! - **Maker** tries to claim all positions in some winning set.
//! - **Breaker** tries to prevent that.
//!
//! This module provides the [`Game`] struct, composed of the [`GameRules`] that holds the
//! poset and winning configurations and the [`GameState`] that tracks the mutable game
//! progress.
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use crate::poset::Poset;
use thiserror::Error;

/// A data structure for a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
#[derive(Debug, Clone)]
pub struct Game {
    rules: Arc<GameRules>,
    state: GameState,
}

impl Game {
    /// Creates a new `Game` from a [`Poset`], a collection of winning sets, and two players.
    pub fn new(
        poset: Poset<Position>,
        winning_sets: Vec<WinningSet>,
        first_player: PlayerRole,
        second_player: PlayerRole,
    ) -> Result<Self, GameError> {
        let rules = Arc::new(GameRules::new(
            poset,
            winning_sets,
            first_player,
            second_player,
        )?);
        let state = GameState::new(&rules);

        Ok(Self { rules, state })
    }

    /// Creates a new `Game` with given `GameRules`
    pub fn new_with_rules(rules: GameRules) -> Self {
        let rules = Arc::new(rules);
        let state = GameState::new(&rules);

        Self { rules, state }
    }

    /// Resets the game with the same `GameRules` and a clean `GameState`.
    pub fn reset(&mut self) {
        self.state = GameState::new(&self.rules);
    }

    /// Returns the poset of the `Game`.
    pub fn poset(&self) -> &Poset<Position> {
        &self.rules.poset()
    }

    /// Returns the winning sets of the `Game`.
    pub fn winning_sets(&self) -> &Vec<WinningSet> {
        &self.rules.winning_sets()
    }

    /// Returns the players on the current game.
    pub fn players(&self) -> &[Player; 2] {
        self.rules.players()
    }

    /// Returns the [`GameConvention`] of the current game.
    pub fn game_convention(&self) -> GameConvention {
        self.rules.game_convention()
    }

    /// Checks if a [`Position`] belongs in the board.
    pub fn contains_position(&self, pos: &Position) -> bool {
        self.rules.contains_position(pos)
    }

    /// Returns the result of the game if it has ended.
    pub fn result(&self) -> Option<GameResult> {
        self.state.result()
    }

    /// Returns the player that is next to play if the game has not ended.
    pub fn current_player(&self) -> Option<Player> {
        self.state.current_player()
    }

    /// Checks if a position has been claimed by a player.
    pub fn is_position_claimed(&self, pos: &Position) -> bool {
        self.state.is_position_claimed(pos)
    }

    /// Checks if a position can be claimed in the next move.
    pub fn is_position_available(&self, pos: &Position) -> bool {
        self.state.is_position_available(pos)
    }

    /// Returns the [`Player`] that has claimed a position, if there is any.
    pub fn position_owner(&self, pos: &Position) -> Option<&Player> {
        self.state.position_owner(pos)
    }

    /// Returns a map of the positions that have already been claimed by a player.
    pub fn claimed_positions(&self) -> &HashMap<Position, Player> {
        &self.state.claimed_pos
    }

    /// Returns an iterator over the sets that can still give a win to a Maker and contain
    /// a given position.
    pub fn achievable_sets_containing(&self, pos: &Position) -> impl Iterator<Item = &WinningSet> {
        self.rules.winning_set_ids_containing(pos).filter_map(|id| {
            (!self.state.is_set_discarded(&id)).then(|| {
                self.rules
                    .winning_set(&id)
                    .expect("id must be valid because it originated from this collection")
            })
        })
    }

    /// Returns the positions that can be claimed in the next move.
    pub fn available_positions(&self) -> &HashSet<Position> {
        self.state.available_positions()
    }

    /// Attempts to apply a move to the game.
    ///
    /// Returns `Ok(Some(result))` if the move ends the game, `Ok(None)` if the game continues.
    /// If the move is invalid, returns an `Err(GameError)`.
    pub fn apply_move(&mut self, m: Move) -> Result<Option<GameResult>, GameError> {
        self.validate_move(&m)?;

        self.process_move(m);

        Ok(self.process_result_after_move(&m))
    }

    /// Applies a sequence of moves in order.
    ///
    /// Stops at the first invalid move and returns the error. If all moves are valid,
    /// returns the game result after the last move (or `Ok(None)` if the game continues).
    ///
    /// On error, the game state reflects all moves applied up to (but not including)
    /// the invalid move.
    pub fn apply_move_sequence(
        &mut self,
        ms: &MoveSequence,
    ) -> Result<Option<GameResult>, GameError> {
        for m in ms.moves() {
            self.apply_move(*m)?;
        }
        Ok(self.state.result())
    }

    fn validate_move(&self, m: &Move) -> Result<(), GameError> {
        if !self.contains_position(&m.position) {
            return Err(GameError::PositionNotFound(m.position));
        }

        self.state.is_move_valid(&m)
    }

    fn process_move(&mut self, m: Move) {
        // it is important to first assign the position before updating the rest of the state
        self.state.assign_position(m.position, m.player);

        self.update_available_positions_after_move(&m)
            .expect("position should be in poset");

        self.update_discarded_sets_after_move(&m);
    }

    fn process_result_after_move(&mut self, m: &Move) -> Option<GameResult> {
        let result = self.check_result_after_move(m);

        if result.is_none() {
            self.advance_turn();
        } else {
            self.set_result(result);
            self.state.current_player = None;
        }

        result
    }

    fn achievable_set_ids_containing(&self, pos: &Position) -> impl Iterator<Item = WinningSetId> {
        self.rules
            .winning_set_ids_containing(pos)
            .filter(|id| !self.state.is_set_discarded(&id))
    }

    fn update_available_positions_after_move(&mut self, m: &Move) -> Result<(), GameError> {
        let cover_set = self.rules.positions_covering(&m.position)?;
        for pos in cover_set {
            let all_covered_claimed = self
                .rules
                .positions_covered(pos)?
                .all(|c| self.state.is_position_claimed(c));
            if all_covered_claimed {
                self.state.available_pos.insert(*pos);
            }
        }
        self.state.available_pos.remove(&m.position);
        Ok(())
    }

    fn update_discarded_sets_after_move(&mut self, m: &Move) {
        let sets_to_discard: Vec<WinningSetId> = self
            .achievable_set_ids_containing(&m.position)
            .filter(|id| {
                !self
                    .rules
                    .winning_set(id)
                    .expect("id must be valid because it originated from this collection")
                    .is_achievable(&self.state.claimed_pos)
            })
            .collect();

        for id in sets_to_discard {
            self.state.discarded_sets.insert(id);
        }
    }

    fn set_result(&mut self, result: Option<GameResult>) {
        self.state.result = result;
    }

    fn check_result_after_move(&self, m: &Move) -> Option<GameResult> {
        // handle case where no sets can be claimed
        if self.state.discarded_sets.len() == self.rules.winning_sets.len() {
            if let Some(breaker) = self.rules.players.iter().find(|pl| pl.is_breaker()) {
                Some(GameResult::Victory(*breaker))
            } else {
                Some(GameResult::Draw)
            }
        } else if m.player.is_maker() {
            if self.achievable_set_ids_containing(&m.position).any(|id| {
                self.rules
                    .winning_set(&id)
                    .expect("id must be valid because it originated from this collection")
                    .owner(&self.state.claimed_pos)
                    .is_some_and(|pl| pl == m.player)
            }) {
                Some(GameResult::Victory(m.player))
            } else {
                None
            }
        } else {
            None
        }
    }

    fn advance_turn(&mut self) {
        let current = self
            .current_player()
            .expect("there should be some player if game has not finished yet");
        self.state.current_player = Some(if current == self.rules.players[0] {
            self.rules.players[1]
        } else {
            self.rules.players[0]
        });
    }
}

/// The rules of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// The struct consists of a [`Poset<Position>`], a collection of sets of positions, and
/// two players.
#[derive(Debug)]
pub struct GameRules {
    poset: Poset<Position>,
    winning_sets: WinningSetList,
    players: [Player; 2],
}

impl GameRules {
    /// Creates new `GameRules` from a [`Poset`], a collection of winning sets, and two players.
    pub fn new(
        poset: Poset<Position>,
        winning_sets: Vec<WinningSet>,
        first_player: PlayerRole,
        second_player: PlayerRole,
    ) -> Result<Self, GameError> {
        if poset.is_empty() {
            return Err(GameError::EmptyBoard);
        }

        if winning_sets.is_empty() {
            return Err(GameError::NoWinningSets);
        }

        if winning_sets.iter().any(|s| s.is_empty()) {
            return Err(GameError::EmptyWinningSet);
        }

        let winning_sets: WinningSetList = winning_sets.into_iter().collect();

        // assert all winning sets are subsets of the poset
        if let Some(set) = winning_sets
            .0
            .iter()
            .find(|s| !poset.contains_all_elements(s.positions()))
        {
            return Err(GameError::SetNotSubsetOfPoset(set.clone()));
        }

        if first_player == second_player && first_player == PlayerRole::Breaker {
            return Err(GameError::BothPlayersAreBreaker);
        }

        let (player_one, player_two) = (Player::A(first_player), Player::B(second_player));

        Ok(Self {
            poset,
            winning_sets,
            players: [player_one, player_two],
        })
    }

    /// Returns the poset of the `GameRules`.
    pub fn poset(&self) -> &Poset<Position> {
        &self.poset
    }

    /// Returns the winning sets of the `GameRules`.
    pub fn winning_sets(&self) -> &Vec<WinningSet> {
        &self.winning_sets.vec()
    }

    /// Returns the players on the current `GameRules`.
    pub fn players(&self) -> &[Player; 2] {
        &self.players
    }

    /// Returns the [`GameConvention`] of the current `GameRules`.
    pub fn game_convention(&self) -> GameConvention {
        if self.players().iter().any(|pl| pl.is_breaker()) {
            GameConvention::MakerBreaker
        } else {
            GameConvention::MakerMaker
        }
    }

    /// Checks if a [`Position`] belongs in the board.
    pub fn contains_position(&self, pos: &Position) -> bool {
        self.poset.contains_element(pos)
    }

    /// Returns the positions covered (i.e. the predecessors) of a given position.
    ///
    /// If there are no predecessors it returns an empty iterator. Returns an error if the
    /// position is not in the poset.
    pub fn positions_covered(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .covered_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    /// Returns the positions covering (i.e. the succesors) of a given position.
    ///
    /// If there are no successors it returns an empty iterator. Returns an error if the
    /// position is not in the poset.
    pub fn positions_covering(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .cover_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    fn winning_set_ids_containing(&self, pos: &Position) -> impl Iterator<Item = WinningSetId> {
        self.winning_sets.set_ids_containing(pos)
    }

    fn winning_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.winning_sets.get_set(id)
    }
}

/// A data structure to store the state of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// Stores the mutable state of a single game: whose turn it is, which positions
/// have been claimed, which are currently available, discarded winning sets,
/// and the final result (if any).
#[derive(Debug, Clone)]
pub struct GameState {
    current_player: Option<Player>,
    claimed_pos: HashMap<Position, Player>,
    available_pos: HashSet<Position>,
    discarded_sets: HashSet<WinningSetId>,
    result: Option<GameResult>,
}

impl GameState {
    /// Creates a `GameState` given some `GameRules`.
    fn new(rules: &GameRules) -> Self {
        let available_pos = rules.poset.minimal_elements().copied().collect();

        Self {
            current_player: Some(rules.players[0]),
            claimed_pos: HashMap::new(),
            available_pos,
            discarded_sets: HashSet::new(),
            result: None,
        }
    }

    /// Returns the result of the game if it has ended.
    fn result(&self) -> Option<GameResult> {
        self.result
    }

    fn is_game_finished(&self) -> bool {
        self.result().is_some()
    }

    fn current_player(&self) -> Option<Player> {
        self.current_player
    }

    fn position_owner(&self, pos: &Position) -> Option<&Player> {
        self.claimed_pos.get(pos)
    }

    fn is_position_claimed(&self, pos: &Position) -> bool {
        self.claimed_pos.contains_key(pos)
    }

    fn is_position_available(&self, pos: &Position) -> bool {
        self.available_positions().contains(pos)
    }

    fn is_set_discarded(&self, set_id: &WinningSetId) -> bool {
        self.discarded_sets.contains(set_id)
    }

    fn assign_position(&mut self, pos: Position, player: Player) -> Option<Player> {
        self.claimed_pos.insert(pos, player)
    }

    fn is_move_valid(&self, m: &Move) -> Result<(), GameError> {
        if self.is_game_finished() {
            return Err(GameError::InvalidMove(InvalidMove::GameHasFinished));
        }

        if self
            .current_player
            .expect("there should be some player if game has not finished yet")
            != m.player
        {
            return Err(GameError::InvalidMove(InvalidMove::OutOfTurn(
                self.current_player.unwrap(),
            )));
        }

        if !self.is_position_available(&m.position) {
            return Err(GameError::InvalidMove(InvalidMove::PositionNotAvailable));
        }

        Ok(())
    }

    fn available_positions(&self) -> &HashSet<Position> {
        &self.available_pos
    }
}

/// Errors that can occur when interacting with a [`Game`].
#[derive(Debug, Error)]
pub enum GameError {
    #[error("Failed to create new Game because the board would be empty")]
    EmptyBoard,
    #[error("Failed to create new Game because there is an empty winning set")]
    EmptyWinningSet,
    #[error("Failed to create new Game because there is no winning sets")]
    NoWinningSets,
    #[error("Failed to create new Game because {0} is not a subset of the poset")]
    SetNotSubsetOfPoset(WinningSet),
    #[error("Failed to make move: {0}")]
    InvalidMove(InvalidMove),
    #[error("Failed to find position {0} on the game's board")]
    PositionNotFound(Position),
    #[error("Failed to create new Game because both players can't be Breaker")]
    BothPlayersAreBreaker,
}

/// Kinds of invalid moves
#[derive(Debug, Clone)]
pub enum InvalidMove {
    GameHasFinished,
    PositionNotAvailable,
    OutOfTurn(Player),
}

impl std::fmt::Display for InvalidMove {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reason = match self {
            InvalidMove::GameHasFinished => String::from("the game has already finished"),
            InvalidMove::PositionNotAvailable => String::from("the position is not available"),
            InvalidMove::OutOfTurn(player) => format!("it is {player}'s turn"),
        };

        write!(f, "Invalid move: {reason}.")
    }
}

#[derive(Debug, Clone, Copy)]
pub enum GameConvention {
    MakerMaker,
    MakerBreaker,
}

/// The outcome of a finished game.
#[derive(Debug, Clone, Copy)]
pub enum GameResult {
    /// The specified player won.
    Victory(Player),
    /// No player can win; the game ended in a draw.
    Draw,
}

impl std::fmt::Display for GameResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameResult::Victory(player) => write!(f, "{} won!", player),
            GameResult::Draw => write!(f, "Game ended in a draw."),
        }
    }
}

/// A collection of winning configurations, each represented as a [`WinningSet`].
///
/// All of the winning sets in the collection should be non-empty, and the collection
/// should have at least one winning set.
///
/// Each set is assigned an implicit [`WinningSetId`] (its index in the collection).
/// The order of sets is stable but otherwise semantically irrelevant.
#[derive(Debug, Clone)]
struct WinningSetList(Vec<WinningSet>);

impl WinningSetList {
    fn vec(&self) -> &Vec<WinningSet> {
        &self.0
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn get_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.0.get(id.0)
    }

    fn set_ids(&self) -> impl Iterator<Item = WinningSetId> {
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

impl FromIterator<WinningSet> for WinningSetList {
    fn from_iter<T: IntoIterator<Item = WinningSet>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

/// A set of positions that, if entirely claimed by a Maker, constitutes a win.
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

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn contains_pos(&self, pos: &Position) -> bool {
        self.0.contains(pos)
    }

    /// Checks if a `WinningSet` can be the win condition of some Maker.
    fn is_achievable(&self, claimed_pos: &HashMap<Position, Player>) -> bool {
        let mut owners = self.0.iter().filter_map(|pos| claimed_pos.get(pos));
        let Some(first) = owners.next() else {
            return true;
        };
        if first.is_breaker() {
            return false;
        }
        owners.all(|pl| pl == first)
    }

    /// Returns the Maker that has claimed all the positions of a `WinningSet` if there is one.
    fn owner(&self, claimed_pos: &HashMap<Position, Player>) -> Option<Player> {
        let mut potential_owners = self.0.iter().map(|pos| claimed_pos.get(pos));

        let first = potential_owners
            .next()
            .expect("iterator should not be empty because winning set should not be empty");

        match first {
            Some(player) => {
                if player.is_maker() {
                    if potential_owners.all(|o| o == Some(player)) {
                        Some(*player)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            None => None,
        }
    }
}

impl From<HashSet<Position>> for WinningSet {
    fn from(value: HashSet<Position>) -> Self {
        Self(value)
    }
}

impl FromIterator<Position> for WinningSet {
    fn from_iter<T: IntoIterator<Item = Position>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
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
struct WinningSetId(usize);

impl From<usize> for WinningSetId {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

/// A position in the game’s poset, represented as a unique index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position(usize);

impl Position {
    fn index(&self) -> usize {
        self.0
    }
}

impl From<usize> for Position {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The role a player takes in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerRole {
    /// Aims to claim an entire winning set.
    Maker,
    /// Aims to prevent Maker from claiming any winning set.
    Breaker,
}

impl std::fmt::Display for PlayerRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlayerRole::Maker => write!(f, "Maker"),
            PlayerRole::Breaker => write!(f, "Breaker"),
        }
    }
}

/// A participant in the game, combining an identity (A/B) with a role (Maker/Breaker).
///
/// In Maker‑Maker games, both players are `PlayerRole::Maker`; in Maker‑Breaker games,
/// one is Maker and the other Breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Player {
    A(PlayerRole),
    B(PlayerRole),
}

impl Player {
    fn player_role(&self) -> PlayerRole {
        match self {
            Player::A(player_role) => *player_role,
            Player::B(player_role) => *player_role,
        }
    }

    fn is_maker(&self) -> bool {
        match self.player_role() {
            PlayerRole::Maker => true,
            PlayerRole::Breaker => false,
        }
    }

    fn is_breaker(&self) -> bool {
        match self.player_role() {
            PlayerRole::Maker => false,
            PlayerRole::Breaker => true,
        }
    }
}

impl std::fmt::Display for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Player::A(player_role) => write!(f, "Player A ({})", player_role),
            Player::B(player_role) => write!(f, "Player B ({})", player_role),
        }
    }
}

/// A data structure for moves consisting in a `Player` and a `Position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Move {
    player: Player,
    position: Position,
}

impl Move {
    /// Creates a `Move` given a [`Player`] and a [`Position`].
    pub fn new(player: Player, pos: Position) -> Self {
        Self {
            player,
            position: pos,
        }
    }

    pub fn player(&self) -> Player {
        self.player
    }

    pub fn position(&self) -> Position {
        self.position
    }
}

/// An ordered list of moves, used to record game history or to replay a sequence.
#[derive(Debug, Clone, Default)]
pub struct MoveSequence(Vec<Move>);

impl MoveSequence {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn push_move(&mut self, m: Move) {
        self.0.push(m);
    }

    /// Creates a new `MoveSequence` from an iterator of [`Position`]s alternating between
    /// two players.
    ///
    /// The sequence is built with the first [`Move`] consisting on the first position in
    /// the iterator and `first_player`, then the second [`Move`] asigns the second position
    /// in the iterator to `second_player`, and so on until the iterator is consumed.
    pub fn from_alternating_positions(
        first_player: Player,
        second_player: Player,
        pos_iter: impl IntoIterator<Item = Position>,
    ) -> Self {
        pos_iter
            .into_iter()
            .zip([first_player, second_player].iter().copied().cycle())
            .map(|(pos, player)| Move::new(player, pos))
            .collect()
    }

    pub fn moves(&self) -> impl Iterator<Item = &Move> {
        self.0.iter()
    }
}

impl FromIterator<Move> for MoveSequence {
    fn from_iter<T: IntoIterator<Item = Move>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}
