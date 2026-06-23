//! Implements a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
//!
//! The game is played on a partially ordered set (poset) of positions. Players alternate
//! claiming positions that are “available” (all lesser positions in the poset must already
//! be claimed). The goal depends on the player role:
//! - **Maker** tries to claim all positions in some winning set.
//! - **Breaker** tries to prevent that their opponent claims any winning set.
//! - **Avoider** tries to not claim all the positions in any winning set.
//! - **Enforcer** tries to force their opponent to claim some winning set.
//!
//! This module provides the [`Game`] struct, composed of the [`GameRules`] that holds the
//! poset and winning configurations and the [`GameState`] that tracks the mutable game
//! progress.
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use thiserror::Error;

use crate::{
    game::{
        board::{GameBoard, GameBoardError, Position, poset::Poset},
        rules::{GameRules, Player, PlayerId, PlayerRole},
        state::GameState,
    },
    pattern::PatternEvaluator,
};

pub mod board;
pub mod rules;
pub mod state;

#[derive(Debug, Error)]
pub enum CollectionParseError {
    #[error("Failed to create a new {collection_name} because it cannot be empty")]
    EmptyCollection { collection_name: String },
}

/// A data structure for a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
#[derive(Debug, Clone)]
pub struct Game<P>
where
    P: PatternEvaluator + Clone,
    P::State: Clone,
{
    rules: Arc<GameRules<P>>,
    state: GameState<P::State>,
}

impl<P> Game<P>
where
    P: PatternEvaluator + Clone,
    P::State: Clone,
{
    pub fn new(
        evaluator_config: P::Config,
        poset: Poset<Position>,
        first_player_role: PlayerRole,
        second_player_role: PlayerRole,
    ) -> Result<Self, GameError> {
        let rules = Arc::new(GameRules::new(
            evaluator_config,
            poset,
            first_player_role,
            second_player_role,
        )?);

        let state = rules.create_state();

        Ok(Self { rules, state })
    }

    /// Creates a new `Game` from a [`Poset`], a collection of winning sets, and two players.
    pub fn new_with_board(
        board: GameBoard<P>,
        first_player_role: PlayerRole,
        second_player_role: PlayerRole,
    ) -> Result<Self, GameError> {
        let rules = Arc::new(GameRules::new_with_board(
            board,
            first_player_role,
            second_player_role,
        )?);

        let state = rules.create_state();

        Ok(Self { rules, state })
    }

    /// Creates a new `Game` with given `GameRules`
    pub fn new_with_rules(rules: GameRules<P>) -> Self {
        let rules = Arc::new(rules);
        let state = rules.create_state();

        Self { rules, state }
    }

    /// Returns a snapshot of the current game state.
    ///
    /// Because [`GameRules`] is wrapped in [`Arc`], this is a cheap clone that
    /// shares the underlying rules. The state is fully cloned.
    pub fn snapshot(&self) -> Self {
        self.clone()
    }

    /// Resets the game with the same `GameRules` and a clean `GameState`.
    pub fn reset(&mut self) {
        self.state = self.rules.create_state();
    }

    /// Returns a reference to the current game state.
    pub fn state(&self) -> &GameState<P::State> {
        &self.state
    }

    /// Returns a reference to the game rules.
    pub fn rules(&self) -> &GameRules<P> {
        &self.rules
    }

    /// Returns a reference to the game board.
    pub fn board(&self) -> &GameBoard<P> {
        self.rules.board()
    }
    /// Returns the players on the current game.
    pub fn players(&self) -> &[Player; 2] {
        self.rules.players()
    }

    /// Returns the IDs of both players.
    pub fn player_ids(&self) -> [PlayerId; 2] {
        self.rules.player_ids()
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
    /// Returns the ID of the current player, if the game is in progress.
    ///
    /// This is a convenience method. Equivalent to
    /// `self.current_player().map(|p| p.id())`.
    pub fn current_player_id(&self) -> Option<PlayerId> {
        self.state.current_player_id()
    }

    /// Returns the role of the current player, if the game is in progress.
    ///
    /// This is a convenience method. Equivalent to
    /// `self.current_player().map(|p| p.role())`.
    pub fn current_player_role(&self) -> Option<PlayerRole> {
        self.state.current_player_role()
    }

    /// Returns the opponent of the given player.
    ///
    /// # Panics
    ///
    /// Panics if the given `player` is not one of the two players in the game.
    /// This should never happen when using players obtained from [`Game::players()`].
    pub fn opponent(&self, player: &Player) -> &Player {
        self.players().iter().find(|p| &player != p).unwrap()
    }

    /// Returns a reference to the pattern evaluator.
    pub fn evaluator(&self) -> &P {
        self.board().evaluator()
    }

    /// Returns a reference to the pattern evaluator state.
    pub fn evaluator_state(&self) -> &P::State {
        self.state.evaluator_state()
    }

    /// Checks whether a position has been claimed by any player.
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

    /// Returns an iterator over all positions on the board.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.rules.board.poset.elements()
    }

    /// Returns an iterator over all positions that are **not yet claimed**.
    ///
    /// Note: This includes positions that are not currently available due to
    /// unclaimed predecessors in the poset.
    pub fn empty_positions(&self) -> impl Iterator<Item = &Position> {
        self.positions()
            .filter(|p| self.claimed_positions().contains_key(p))
    }

    /// Returns a reference to the map of claimed positions and their owners.
    ///
    /// Each key is a board position, and the value is the player who claimed it.
    pub fn claimed_positions(&self) -> &HashMap<Position, Player> {
        self.state.claimed_positions_map()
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
        self.validate_move(m)?;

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

    fn validate_move(&self, m: Move) -> Result<(), GameError> {
        if !self.board().contains_position(&m.position) {
            return Err(GameError::PositionNotFound(m.position));
        }

        self.state.is_move_valid(&m)
    }

    fn process_move(&mut self, m: Move) {
        // it is important to first assign the position before updating the rest of the state
        self.state.assign_position(m.position, m.player);

        self.update_available_positions_after_move(&m)
            .expect("position should be in poset");

        self.update_evaluator_state_after_move(&m);
    }

    fn process_result_after_move(&mut self, m: &Move) -> Option<GameResult> {
        let eval = self.evaluator().evaluate(
            m.position,
            m.player,
            &self.state.claimed_pos,
            self.evaluator_state(),
        );
        let result = self.rules.game_convention.game_result(self.players(), eval);

        if result.is_none() {
            self.advance_turn();
        } else {
            self.set_result(result);
            self.state.current_player = None;
        }

        result
    }

    fn update_available_positions_after_move(&mut self, m: &Move) -> Result<(), GameError> {
        let cover_set = self.rules.board.positions_covering(&m.position)?;
        for pos in cover_set {
            let all_covered_claimed = self
                .rules
                .board
                .positions_covered(pos)?
                .all(|c| self.state.is_position_claimed(c));
            if all_covered_claimed {
                self.state.available_pos.insert(*pos);
            }
        }
        self.state.available_pos.remove(&m.position);
        Ok(())
    }

    fn update_evaluator_state_after_move(&mut self, m: &Move) {
        self.rules.pattern_evaluator().update_state(
            m.position,
            m.player,
            &self.state.claimed_pos,
            &mut self.state.pattern_eval,
        );
    }

    fn set_result(&mut self, result: Option<GameResult>) {
        self.state.result = result;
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

/// Errors that can occur when interacting with a [`Game`].
#[derive(Debug, Error)]
pub enum GameError {
    #[error("Failed to make move: {0}")]
    InvalidMove(InvalidMove),
    #[error("Failed to find position {0} on the game's board")]
    PositionNotFound(Position),
    #[error(
        "Failed to create new Game because players are not compatible with any supported game convention"
    )]
    InvalidPlayers,
    #[error("Failed to create new Game because the board is invalid:\n{0}")]
    InvalidBoard(#[from] GameBoardError),
    #[error("Failed to create new Game because the rules are invalid:\n{0}")]
    InvalidRules(String),
}

/// Kinds of invalid moves
#[derive(Debug, Clone)]
pub enum InvalidMove {
    GameHasFinished,
    PositionNotAvailable,
    PlayerNotInGame(Player),
    OutOfTurn(Player),
}

impl std::fmt::Display for InvalidMove {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reason = match self {
            InvalidMove::GameHasFinished => String::from("the game has already finished"),
            InvalidMove::PositionNotAvailable => String::from("the position is not available"),
            InvalidMove::OutOfTurn(player) => format!("it is {player}'s turn"),
            InvalidMove::PlayerNotInGame(player) => format!("player {player} is not in the game"),
        };

        write!(f, "Invalid move: {reason}.")
    }
}

/// The outcome of a finished game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl From<(Player, Position)> for Move {
    fn from(value: (Player, Position)) -> Self {
        Self::new(value.0, value.1)
    }
}

impl std::fmt::Display for Move {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.player, self.position)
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

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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

impl std::fmt::Display for MoveSequence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for chunk in self.0.chunks(2) {
            match chunk {
                [a, b] => writeln!(f, "{a}, {b}")?,
                [last] => writeln!(f, "{last}\n")?,
                _ => unreachable!(),
            }
        }
        Ok(())
    }
}
