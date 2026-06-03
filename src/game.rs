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

use crate::{
    board::{GameBoard, Position},
    convention::GameConvention,
    pattern::PatternEvaluator,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CollectionParseError {
    #[error("Failed to create a new {collection_name} because it cannot be empty")]
    EmptyCollection { collection_name: String },
}

/// A data structure for a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
#[derive(Debug, Clone)]
pub struct Game<P, C>
where
    P: PatternEvaluator,
    C: GameConvention,
{
    rules: Arc<GameRules<P, C>>,
    state: GameState<P::State>,
}

impl<P, C> Game<P, C>
where
    P: PatternEvaluator,
    C: GameConvention,
{
    /// Creates a new `Game` from a [`Poset`], a collection of winning sets, and two players.
    pub fn new(
        poset: GameBoard,
        pattern_evaluator: P,
        game_convention: C,
        first_player: PlayerRole,
        second_player: PlayerRole,
    ) -> Result<Self, GameError> {
        let rules = Arc::new(GameRules::new(
            poset,
            pattern_evaluator,
            game_convention,
            first_player,
            second_player,
        )?);

        let state = rules.create_state();

        Ok(Self { rules, state })
    }

    /// Creates a new `Game` with given `GameRules`
    pub fn new_with_rules(rules: GameRules<P, C>) -> Self {
        let rules = Arc::new(rules);
        let state = rules.create_state();

        Self { rules, state }
    }

    /// Resets the game with the same `GameRules` and a clean `GameState`.
    pub fn reset(&mut self) {
        self.state = self.rules.create_state();
    }

    /// Returns the `GameBoard` of the `Game`.
    pub fn board(&self) -> &GameBoard {
        &self.rules.board
    }
    /// Returns the players on the current game.
    pub fn players(&self) -> &[Player; 2] {
        self.rules.players()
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
        let eval = self.rules.pattern_evaluator.evaluate(
            m.position,
            m.player,
            &self.state.claimed_pos,
            self.state.pattern_eval(),
        );
        let result = self.rules.game_convention.game_result(self.players(), eval);
        // let result = self.check_result_after_move(m);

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
        self.rules.pattern_evaluator.update_state(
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

/// The rules of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// The struct consists of a [`Poset<Position>`], a collection of sets of positions, and
/// two players.
#[derive(Debug, Clone)]
pub struct GameRules<P: PatternEvaluator, C: GameConvention> {
    board: GameBoard,
    pattern_evaluator: P,
    game_convention: C,
    players: [Player; 2],
}

impl<P: PatternEvaluator, C: GameConvention> GameRules<P, C> {
    /// Creates a new `GameRules` struct.
    pub fn new(
        board: GameBoard,
        pattern_evaluator: P,
        game_convention: C,
        first_player: PlayerRole,
        second_player: PlayerRole,
    ) -> Result<Self, GameError> {
        if !game_convention.validate_players(&[first_player, second_player]) {
            return Err(GameError::InvalidPlayers);
        }

        let (player_one, player_two) = (Player::A(first_player), Player::B(second_player));

        Ok(Self {
            board,
            pattern_evaluator,
            game_convention,
            players: [player_one, player_two],
        })
    }

    /// Creates a `GameState` from `GameRules`.
    fn create_state(&self) -> GameState<P::State> {
        GameState {
            current_player: Some(self.players[0]),
            claimed_pos: HashMap::new(),
            available_pos: self.board.starting_positions().copied().collect(),
            pattern_eval: self.pattern_evaluator.init_state(),
            result: None,
        }
    }

    /// Returns the poset of the `GameRules`.
    pub fn poset(&self) -> &GameBoard {
        &self.board
    }

    /// Returns the players on the current `GameRules`.
    pub fn players(&self) -> &[Player; 2] {
        &self.players
    }
}

/// A data structure to store the state of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// Stores the mutable state of a single game: whose turn it is, which positions
/// have been claimed, which are currently available, discarded winning sets,
/// and the final result (if any).
#[derive(Debug, Clone)]
pub struct GameState<S> {
    current_player: Option<Player>,
    claimed_pos: HashMap<Position, Player>,
    available_pos: HashSet<Position>,
    pattern_eval: S,
    result: Option<GameResult>,
}

impl<S> GameState<S> {
    pub fn pattern_eval(&self) -> &S {
        &self.pattern_eval
    }

    pub fn claimed_positions(&self) -> &HashMap<Position, Player> {
        &self.claimed_pos
    }

    fn pattern_eval_mut(&mut self) -> &mut S {
        &mut self.pattern_eval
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
    #[error("Failed to make move: {0}")]
    InvalidMove(InvalidMove),
    #[error("Failed to find position {0} on the game's board")]
    PositionNotFound(Position),
    #[error("Failed to create new Game because players are not compatible with the convention")]
    InvalidPlayers,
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

/// The role a player takes in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerRole {
    /// Aims to claim an entire winning set.
    Maker,
    /// Aims to prevent their from claiming any winning set.
    Breaker,
    /// Aims to not claim any winning set in its entirety.
    Avoider,
    /// Aims to force their opponent to claim a winning set.
    Enforcer,
}

impl std::fmt::Display for PlayerRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlayerRole::Maker => write!(f, "Maker"),
            PlayerRole::Breaker => write!(f, "Breaker"),
            PlayerRole::Avoider => write!(f, "Avoider"),
            PlayerRole::Enforcer => write!(f, "Enforcer"),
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
    pub fn role(&self) -> PlayerRole {
        match self {
            Player::A(player_role) => *player_role,
            Player::B(player_role) => *player_role,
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
