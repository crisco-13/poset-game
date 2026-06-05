use crate::{
    convention::GameConvention,
    game::{GameError, board::GameBoard, state::GameState},
    pattern::PatternEvaluator,
};

/// The rules of a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// The struct consists of a [`Poset<Position>`], a collection of sets of positions, and
/// two players.
#[derive(Debug, Clone)]
pub struct GameRules<P: PatternEvaluator, C: GameConvention> {
    pub(super) board: GameBoard,
    pub(super) pattern_evaluator: P,
    pub(super) game_convention: C,
    pub(super) players: [Player; 2],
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
    pub(super) fn create_state(&self) -> GameState<P::State> {
        GameState::new(
            self.players[0],
            self.board.starting_positions().copied().collect(),
            self.pattern_evaluator.init_state(),
        )
    }

    /// Returns the poset of the `GameRules`.
    pub fn poset(&self) -> &GameBoard {
        &self.board
    }

    /// Returns the players on the current `GameRules`.
    pub fn players(&self) -> &[Player; 2] {
        &self.players
    }

    pub fn board(&self) -> &GameBoard {
        &self.board
    }

    pub fn pattern_evaluator(&self) -> &P {
        &self.pattern_evaluator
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
