use std::collections::{HashMap, HashSet};

use crate::game::{
    GameError, GameResult, InvalidMove, Move,
    board::Position,
    rules::{Player, PlayerId, PlayerRole},
};

/// Represents the complete state of a Poset Positional Game.
///
/// This structure maintains all mutable game state including turn tracking,
/// position ownership, availability, pattern evaluation, and game results.
///
/// For more information on Poset Positional Games, see the paper:
/// [Poset Positional Games](https://arxiv.org/pdf/2404.07700).
///
/// # Type Parameters
///
/// * `S` - The pattern evaluation state type, used to track winning pattern progress
#[derive(Debug, Clone)]
pub struct GameState<S> {
    /// The player whose turn it currently is, or `None` if the game has concluded
    pub(super) current_player: Option<Player>,
    /// Maps claimed positions to the players who claimed them
    pub(super) claimed_pos: HashMap<Position, Player>,
    /// Set of positions that can be claimed this turn
    pub(super) available_pos: HashSet<Position>,
    /// Pattern evaluation state for tracking winning patterns
    pub(super) pattern_eval: S,
    /// The result of the game if it has concluded, `None` if still in progress
    pub(super) result: Option<GameResult>,
}

impl<S> GameState<S> {
    /// Creates a new game state with the given initial configuration.
    ///
    /// # Arguments
    ///
    /// * `first_player` - The player who will take the first turn
    /// * `starting_positions` - All positions initially available to claim
    /// * `init_eval` - Initial state for pattern evaluation
    pub(super) fn new(
        first_player: Player,
        starting_positions: HashSet<Position>,
        init_eval: S,
    ) -> Self {
        Self {
            current_player: Some(first_player),
            claimed_pos: HashMap::new(),
            available_pos: starting_positions,
            pattern_eval: init_eval,
            result: None,
        }
    }

    /// Returns a reference to the pattern evaluation state.
    ///
    /// This can be used to access the public interface offered by the current pattern
    /// evaluator.
    pub fn evaluator_state(&self) -> &S {
        &self.pattern_eval
    }

    /// Returns a reference to the map of claimed positions and their owners.
    ///
    /// Each key is a board position, and the value is the player who claimed it.
    pub fn claimed_positions_map(&self) -> &HashMap<Position, Player> {
        &self.claimed_pos
    }

    /// Returns the result of the game if it has ended.
    ///
    /// Returns `Some(GameResult)` if the game has concluded (win, loss, or draw),
    /// or `None` if the game is still in progress.
    pub fn result(&self) -> Option<GameResult> {
        self.result
    }

    /// Checks whether the game has finished.
    ///
    /// Returns `true` if a result has been determined, `false` otherwise.
    pub fn is_game_finished(&self) -> bool {
        self.result().is_some()
    }

    /// Returns the player that is next to move if the game is in progress.
    ///
    /// Returns `None` if the game has already finished.
    pub fn current_player(&self) -> Option<Player> {
        self.current_player
    }

    /// Returns the ID of the current player if the game is in progress.
    ///
    /// This is a convenience method that extracts just the player ID.
    pub fn current_player_id(&self) -> Option<PlayerId> {
        self.current_player.map(|p| p.id())
    }

    /// Returns the role of the current player if the game is in progress.
    ///
    /// This is a convenience method that extracts just the player role.
    pub fn current_player_role(&self) -> Option<PlayerRole> {
        self.current_player.map(|p| p.role())
    }

    /// Returns the owner of a given position, if it has been claimed.
    ///
    /// Returns `Some(Player)` if the position has been claimed, `None` if available.
    pub fn position_owner(&self, pos: &Position) -> Option<Player> {
        self.claimed_pos.get(pos).copied()
    }

    /// Checks whether a position has been claimed by any player.
    pub fn is_position_claimed(&self, pos: &Position) -> bool {
        self.claimed_pos.contains_key(pos)
    }

    /// Checks whether a position can be claimed this turn.
    pub fn is_position_available(&self, pos: &Position) -> bool {
        self.available_positions().contains(pos)
    }

    /// Assigns a position to a player.
    ///
    /// Returns the previous owner of the position if it was already claimed,
    /// or `None` if the position was previously unclaimed.
    pub(super) fn assign_position(&mut self, pos: Position, player: Player) -> Option<Player> {
        self.claimed_pos.insert(pos, player)
    }

    /// Validates whether a move can be legally made in the current game state.
    ///
    /// A move is valid if:
    /// - The game has not finished
    /// - It is the moving player's turn
    /// - The target position is available (can be claimed this turn)
    ///
    /// # Returns
    ///
    /// * `Ok(())` if the move is valid
    /// * `Err(GameError::InvalidMove)` with details about why the move is invalid
    pub fn is_move_valid(&self, m: &Move) -> Result<(), GameError> {
        if self.is_game_finished() {
            return Err(GameError::InvalidMove(InvalidMove::GameHasFinished));
        }

        let Some(current_player) = self.current_player else {
            return Err(GameError::InvalidMove(InvalidMove::PlayerNotInGame(
                m.player,
            )));
        };

        if current_player != m.player {
            return Err(GameError::InvalidMove(InvalidMove::OutOfTurn(
                current_player,
            )));
        }

        if !self.is_position_available(&m.position) {
            return Err(GameError::InvalidMove(InvalidMove::PositionNotAvailable));
        }

        Ok(())
    }

    /// Returns the set of positions that can be claimed this turn.
    pub fn available_positions(&self) -> &HashSet<Position> {
        &self.available_pos
    }
}
