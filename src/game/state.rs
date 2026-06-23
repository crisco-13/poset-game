use std::collections::{HashMap, HashSet};

use crate::game::{
    GameError, GameResult, InvalidMove, Move,
    board::Position,
    rules::{Player, PlayerId, PlayerRole},
};

/// A data structure to store the state of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// Stores the mutable state of a single game: whose turn it is, which positions
/// have been claimed, which are currently available, discarded winning sets,
/// and the final result (if any).
#[derive(Debug, Clone)]
pub struct GameState<S> {
    pub(super) current_player: Option<Player>,
    pub(super) claimed_pos: HashMap<Position, Player>,
    pub(super) available_pos: HashSet<Position>,
    pub(super) pattern_eval: S,
    pub(super) result: Option<GameResult>,
}

impl<S> GameState<S> {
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

    pub fn claimed_positions(&self) -> &HashMap<Position, Player> {
        &self.claimed_pos
    }

    /// Returns the result of the game if it has ended.
    pub fn result(&self) -> Option<GameResult> {
        self.result
    }

    pub fn is_game_finished(&self) -> bool {
        self.result().is_some()
    }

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

    pub fn is_position_claimed(&self, pos: &Position) -> bool {
        self.claimed_pos.contains_key(pos)
    }

    pub fn is_position_available(&self, pos: &Position) -> bool {
        self.available_positions().contains(pos)
    }

    pub fn assign_position(&mut self, pos: Position, player: Player) -> Option<Player> {
        self.claimed_pos.insert(pos, player)
    }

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

    pub fn available_positions(&self) -> &HashSet<Position> {
        &self.available_pos
    }
}
