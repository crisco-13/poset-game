//! Implements a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
//!
//! # Overview
//!
//! A poset positional game is played on a partially ordered set (poset) of positions.
//! Players alternate claiming positions that are "available", meaning all positions
//! that are less than it in the poset must already be claimed. The goal depends on
//! the player's role:
//!
//! - **Maker**: Tries to claim all positions in some winning set.
//! - **Breaker**: Tries to prevent the opponent from claiming any winning set.
//! - **Avoider**: Tries to avoid claiming all positions in any winning set.
//! - **Enforcer**: Tries to force the opponent to claim some winning set.
//!
//! The main component in this module is [`Game`]: The core struct that bundles the
//! immutable [`GameRules`] with mutable [`GameState`] to track game progress.
//!
//! # Type Parameter
//!
//! The `P` type parameter represents a [`PatternEvaluator`], which determines how
//! winning patterns are detected on the board. The associated `State` type tracks
//! per-pattern evaluation state throughout the game.
//!
//! # Example
//!
//! ```
//! use poset_game::{examples::{mnk}, Game, GameResult, Move, Poset, PlayerRole};
//!
//! let mut connect_four = mnk::m_n_k_strong(7, 6, 4, true);
//!
//! // Play a move
//! let result = game.apply_move(Move::new(game.current_player().unwrap(), 0));
//! match result {
//!     Ok(Some(GameResult::Victory(p))) => println!("{} wins!", p),
//!     Ok(None) => println!("Game continues..."),
//!     Err(e) => println!("Invalid move: {}", e),
//! }
//! ```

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

/// Error returned when parsing a collection fails due to it being empty.
#[derive(Debug, Error)]
pub enum CollectionParseError {
    /// The collection (e.g., winning sets, players) cannot be empty.
    #[error("Failed to create a new {collection_name} because it cannot be empty")]
    EmptyCollection {
        /// The human-readable name of the collection that was empty.
        collection_name: String,
    },
}

/// The main game struct for a Poset Positional Game.
///
/// `Game` encapsulates both the immutable rules (via [`Arc<GameRules>`]) and the
/// mutable state ([`GameState`]), allowing the game to be cloned cheaply for
/// snapshotting or analysis while sharing the underlying rules.
///
/// # Generic Parameter
///
/// * `P` - A [`PatternEvaluator`] implementation that determines how winning
///   configurations are detected. Must implement `Clone`, and its associated
///   `State` type must also implement `Clone`.
#[derive(Debug, Clone)]
pub struct Game<P>
where
    P: PatternEvaluator + Clone,
    P::State: Clone,
{
    /// The game rules, shared via `Arc` to allow efficient cloning/snapshotting.
    rules: Arc<GameRules<P>>,
    /// The mutable game state tracking claimed positions, available positions,
    /// current player, and result.
    state: GameState<P::State>,
}

impl<P> Game<P>
where
    P: PatternEvaluator + Clone,
    P::State: Clone,
{
    /// Creates a new `Game` from a [`Poset`], evaluator configuration, and player roles.
    ///
    /// This constructor builds the [`GameBoard`] internally from the poset and
    /// evaluator config.
    ///
    /// # Errors
    ///
    /// Returns [`GameError::InvalidBoard`] if the poset cannot be used to create a
    /// valid game board. Returns [`GameError::InvalidPlayers`] if the player role
    /// combination is not supported by any game convention.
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

    /// Creates a new `Game` from a pre-built [`GameBoard`] and two player roles.
    ///
    /// # Errors
    ///
    /// Returns [`GameError::InvalidBoard`] if the board is invalid. Returns
    /// [`GameError::InvalidPlayers`] if the player role combination is not
    /// supported.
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

    /// Creates a new `Game` from existing [`GameRules`].
    ///
    /// This is useful when you want to reuse rules across multiple games or
    /// construct rules through a custom process.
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

    /// Resets the game to its initial state while preserving the same rules.
    ///
    /// All claimed positions, available positions, and the game result are cleared.
    /// The current player is reset to the first player defined in the rules.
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

    /// Returns both players in the game as a fixed-size array of two.
    pub fn players(&self) -> &[Player; 2] {
        self.rules.players()
    }

    /// Returns the IDs of both players.
    pub fn player_ids(&self) -> [PlayerId; 2] {
        self.rules.player_ids()
    }

    /// Returns the result of the game if it has ended.
    ///
    /// # Returns
    ///
    /// * `Some(GameResult)` if the game has concluded with a victory or draw.
    /// * `None` if the game is still in progress.
    pub fn result(&self) -> Option<GameResult> {
        self.state.result()
    }

    /// Returns the player who should move next, if the game is still in progress.
    ///
    /// # Returns
    ///
    /// * `Some(Player)` — the player whose turn it is.
    /// * `None` — the game has already finished.
    pub fn current_player(&self) -> Option<Player> {
        self.state.current_player()
    }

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

    /// Checks whether a position can be claimed this turn.
    ///
    /// A position is available if it has not been claimed and all positions
    /// that precede it in the poset have already been claimed.
    pub fn is_position_available(&self, pos: &Position) -> bool {
        self.state.is_position_available(pos)
    }

    /// Returns the owner of a given position, if it has been claimed.
    ///
    /// # Returns
    ///
    /// * `Some(Player)` — the player who claimed this position.
    /// * `None` — the position is still available.
    pub fn position_owner(&self, pos: &Position) -> Option<Player> {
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

    /// Returns the set of positions that can be claimed this turn.
    ///
    /// These are positions that are unclaimed and have all their predecessors
    /// in the poset already claimed.
    pub fn available_positions(&self) -> &HashSet<Position> {
        self.state.available_positions()
    }

    /// Attempts to apply a move to the game.
    ///
    /// The move is first validated, then applied. After applying, the game
    /// checks whether the move resulted in a terminal state (win or draw).
    ///
    /// # Returns
    ///
    /// * `Ok(Some(GameResult))` — the move ended the game.
    /// * `Ok(None)` — the move was valid and the game continues.
    /// * `Err(GameError)` — the move was invalid (position not found, not
    ///   available, wrong player, or game already finished).
    ///
    /// # Errors
    ///
    /// Returns [`GameError::InvalidMove`] with details about why the move
    /// was rejected.
    pub fn apply_move(&mut self, m: Move) -> Result<Option<GameResult>, GameError> {
        self.validate_move(m)?;

        self.process_move(m);

        Ok(self.process_result_after_move(&m))
    }

    /// Applies a sequence of moves in order.
    ///
    /// Moves are applied one at a time. Processing stops at the first invalid
    /// move and returns the error. If all moves are valid, returns the game
    /// result after the last move (or `Ok(None)` if the game continues).
    ///
    /// # Side Effects
    ///
    /// On error, the game state reflects all moves applied up to (but not
    /// including) the invalid move. Use [`Game::snapshot`] before calling
    /// this method if you need to roll back on failure.
    pub fn apply_move_sequence(
        &mut self,
        ms: &MoveSequence,
    ) -> Result<Option<GameResult>, GameError> {
        for m in ms.moves() {
            self.apply_move(*m)?;
        }
        Ok(self.state.result())
    }

    /// Validates that a move can be legally played.
    fn validate_move(&self, m: Move) -> Result<(), GameError> {
        if !self.board().contains_position(&m.position) {
            return Err(GameError::PositionNotFound(m.position));
        }

        self.state.is_move_valid(&m)
    }

    /// Applies a validated move by updating claimed positions, available positions,
    /// and the pattern evaluator state.
    fn process_move(&mut self, m: Move) {
        // Assign the position before updating the rest of the state,
        // subsequent updates depend on this position being marked as claimed.
        self.state.assign_position(m.position, m.player);

        self.update_available_positions_after_move(&m)
            .expect("position should be in poset");

        self.update_evaluator_state_after_move(&m);
    }

    /// Evaluates whether the move ended the game and updates state accordingly.
    ///
    /// If the game is over, sets the result and clears the current player.
    /// Otherwise, advances the turn to the next player.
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

    /// Updates the set of available positions after a move has been made.
    ///
    /// A position becomes available when all its predecessors in the poset
    /// have been claimed. The newly claimed position is removed from the
    /// available set.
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

    /// Updates the pattern evaluator's internal state to reflect the new move.
    fn update_evaluator_state_after_move(&mut self, m: &Move) {
        self.rules.pattern_evaluator().update_state(
            m.position,
            m.player,
            &self.state.claimed_pos,
            &mut self.state.pattern_eval,
        );
    }

    /// Sets the game result.
    fn set_result(&mut self, result: Option<GameResult>) {
        self.state.result = result;
    }

    /// Advances the turn to the next player.
    ///
    /// # Panics
    ///
    /// Panics if called when the game has already finished (no current player).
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
    /// The attempted move was invalid.
    #[error("Failed to make move: {0}")]
    InvalidMove(InvalidMove),
    /// The specified position does not exist on the game board.
    #[error("Failed to find position {0} on the game's board")]
    PositionNotFound(Position),
    /// The player role combination is incompatible with any supported game convention.
    #[error(
        "Failed to create new Game because players are not compatible with any supported game convention"
    )]
    InvalidPlayers,
    /// The game board configuration is invalid.
    #[error("Failed to create new Game because the board is invalid:\n{0}")]
    InvalidBoard(#[from] GameBoardError),
    /// The game rules contain an invalid configuration.
    #[error("Failed to create new Game because the rules are invalid:\n{0}")]
    InvalidRules(String),
}

/// Reasons why a move is considered invalid.
#[derive(Debug, Clone)]
pub enum InvalidMove {
    /// The game has already finished — no more moves are allowed.
    GameHasFinished,
    /// The position is either already claimed or has unclaimed predecessors in the poset.
    PositionNotAvailable,
    /// The specified player is not one of the two players in this game.
    PlayerNotInGame(Player),
    /// It is not this player's turn.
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
    /// A player has achieved their win condition.
    Victory(Player),
    /// The game ended without a winner (all positions claimed with no player
    /// completing a winning set).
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

/// Represents a single move in the game: a player claiming a position.
///
/// A move is valid when:
/// - The game is still in progress
/// - It is the player's turn
/// - The position is on the board and currently available
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Move {
    player: Player,
    position: Position,
}

impl Move {
    /// Creates a new `Move` from a player and a position.
    pub fn new(player: Player, pos: Position) -> Self {
        Self {
            player,
            position: pos,
        }
    }

    /// Returns the player making this move.
    pub fn player(&self) -> Player {
        self.player
    }

    /// Returns the position being claimed.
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

/// An ordered sequence of moves, typically used to record game history
/// or to replay a sequence of moves.
///
/// # Examples
///
/// ```ignore
/// let mut seq = MoveSequence::new();
/// seq.push_move(Move::new(player1, 3));
/// seq.push_move(Move::new(player2, 7));
///
/// // Or from alternating positions:
/// let seq = MoveSequence::from_alternating_positions(
///     player1, player2, [0, 1, 2, 3]
/// );
/// ```
#[derive(Debug, Clone, Default)]
pub struct MoveSequence(Vec<Move>);

impl MoveSequence {
    /// Creates a new, empty move sequence.
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Returns the number of moves in the sequence.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` if the sequence contains no moves.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Appends a move to the end of the sequence.
    pub fn push_move(&mut self, m: Move) {
        self.0.push(m);
    }

    /// Creates a `MoveSequence` from an iterator of positions, alternating between
    /// two players.
    ///
    /// The first position is assigned to `first_player`, the second to
    /// `second_player`, the third to `first_player` again, and so on.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// let seq = MoveSequence::from_alternating_positions(
    ///     alice, bob, [pos_a, pos_b, pos_c]
    /// );
    /// // Results in: alice claims pos_a, bob claims pos_b, alice claims pos_c
    /// ```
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

    /// Returns an iterator over the moves in this sequence.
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
