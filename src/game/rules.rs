use serde::{Deserialize, Serialize};

use crate::{
    convention::GameConvention,
    game::{
        GameError,
        board::{GameBoard, Position, poset::Poset},
        state::GameState,
    },
    pattern::PatternEvaluator,
};

/// The complete ruleset for a [Poset Positional Game](https://arxiv.org/pdf/2404.07700).
///
/// This struct encapsulates all the components needed to define a positional game:
/// the game board with its position structure, the pattern evaluator for detecting
/// winning configurations, the game convention (defining player interactions), and
/// the two players participating in the game.
///
/// # Type Parameters
///
/// * `P` - A [`PatternEvaluator`] implementation that defines how winning patterns
///   are detected on the game board.
#[derive(Debug, Clone)]
pub struct GameRules<P: PatternEvaluator> {
    /// The game board containing the poset of positions and pattern evaluation logic.
    pub(super) board: GameBoard<P>,
    /// The game convention defining the win condition.
    pub(super) game_convention: GameConvention,
    /// The two players, always stored as [first_player, second_player].
    pub(super) players: [Player; 2],
}

impl<P: PatternEvaluator> GameRules<P> {
    /// Creates a new `GameRules` instance by constructing a fresh game board.
    ///
    /// This constructor builds the complete game rules from its constituent parts,
    /// including creating a new `GameBoard` from the provided evaluator configuration
    /// and poset.
    ///
    /// # Arguments
    ///
    /// * `evaluator_config` - Configuration for the pattern evaluator.
    /// * `poset` - The partially ordered set of positions defining the game board structure.
    /// * `first_player_role` - The role of the first player (Maker, Breaker, Avoider, or Enforcer).
    /// * `second_player_role` - The role of the second player.
    ///
    /// # Returns
    ///
    /// * `Ok(GameRules)` if the game rules were successfully created.
    /// * `Err(GameError)` if the player combination is invalid or the board cannot be created.
    ///
    /// # Errors
    ///
    /// * `GameError::InvalidPlayers` - The combination of player roles is not valid.
    /// * `GameError::InvalidBoard` - The board could not be created from the given configuration.
    pub fn new(
        evaluator_config: P::Config,
        poset: Poset<Position>,
        first_player_role: PlayerRole,
        second_player_role: PlayerRole,
    ) -> Result<Self, GameError> {
        let game_convention = GameConvention::from_players(&first_player_role, &second_player_role)
            .ok_or(GameError::InvalidPlayers)?;

        let (player_one, player_two) = (
            Player::new_first(first_player_role),
            Player::new_second(second_player_role),
        );

        let board =
            GameBoard::new(evaluator_config, poset).map_err(|err| GameError::InvalidBoard(err))?;

        Ok(Self {
            board,
            game_convention,
            players: [player_one, player_two],
        })
    }

    /// Creates a new `GameRules` instance using an existing game board.
    ///
    /// This is useful when you want to reuse a pre-configured board or create
    /// multiple game variations with the same board layout.
    ///
    /// # Arguments
    ///
    /// * `board` - A pre-constructed `GameBoard` to use for this ruleset.
    /// * `first_player_role` - The role of the first player.
    /// * `second_player_role` - The role of the second player.
    ///
    /// # Returns
    ///
    /// * `Ok(GameRules)` if the game rules were successfully created.
    /// * `Err(GameError)` if the player combination is invalid.
    ///
    /// # Errors
    ///
    /// * `GameError::InvalidPlayers` - The combination of player roles is not valid.
    pub fn new_with_board(
        board: GameBoard<P>,
        first_player_role: PlayerRole,
        second_player_role: PlayerRole,
    ) -> Result<Self, GameError> {
        let game_convention = GameConvention::from_players(&first_player_role, &second_player_role)
            .ok_or(GameError::InvalidPlayers)?;

        let (player_one, player_two) = (
            Player::new_first(first_player_role),
            Player::new_second(second_player_role),
        );

        Ok(Self {
            board,
            game_convention,
            players: [player_one, player_two],
        })
    }

    /// Creates a new `GameState` initialized from these game rules.
    ///
    /// The created state starts with the first player as the current player,
    /// all positions unclaimed, and a fresh pattern evaluator state.
    ///
    /// This is a crate-internal method used to begin a new game from the rules.
    pub(super) fn create_state(&self) -> GameState<P::State> {
        GameState::new(
            self.players[0],
            self.board.starting_positions().copied().collect(),
            self.pattern_evaluator().init_state(),
        )
    }

    /// Returns a reference to the game board.
    ///
    /// The board contains both the position structure (poset) and the pattern
    /// evaluator used to detect winning configurations.
    pub fn board(&self) -> &GameBoard<P> {
        &self.board
    }

    /// Returns a reference to the array of players.
    ///
    /// The array always contains exactly two players in order: first player at index 0,
    /// second player at index 1.
    pub fn players(&self) -> &[Player; 2] {
        &self.players
    }

    /// Returns the IDs of both players in order.
    ///
    /// Returns an array where index 0 contains the first player's ID and
    /// index 1 contains the second player's ID.
    pub fn player_ids(&self) -> [PlayerId; 2] {
        self.players.map(|p| p.id)
    }

    /// Returns a reference to the pattern evaluator.
    ///
    /// The pattern evaluator is responsible for determining when winning
    /// patterns are formed on the board.
    pub fn pattern_evaluator(&self) -> &P {
        &self.board.pattern_evaluator
    }

    /// Returns a reference to the game board's poset structure.
    ///
    /// This provides low-level access to the poset structure for advanced use cases
    /// such as custom traversal algorithms or debugging.
    pub fn poset(&self) -> &Poset<Position> {
        &self.board.poset()
    }
}

/// Represents the role a player takes in a positional game.
///
/// These roles define what each player aims to achieve:
///
/// - **Maker**: tries to claim all positions in some winning set.
/// - **Breaker**: tries to prevent their opponent to claim all positions in any winning set.
/// - **Avoider**: tries to avoid claiming all positions in any winning set.
/// - **Enforcer**: tries to make their opponent claim all positions in some winning set.
///
/// The game convention must consist of valid role pairings (e.g. Avoider with Enforcer, but
/// not Breaker with Avoider).
#[derive(
    Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum PlayerRole {
    /// Aims to claim an entire winning set.
    ///
    /// Maker wins if they manage to claim all positions in at least one
    /// of the winning sets defined on the board.
    #[default]
    Maker,

    /// Aims to prevent their opponent from claiming any winning set.
    ///
    /// Breaker wins if they manage to claim at least one position in every
    /// winning set, thereby preventing Maker from achieving their goal.
    Breaker,

    /// Aims to avoid claiming any winning set in its entirety.
    ///
    /// Avoider loses if they end up claiming all positions in any winning set.
    Avoider,

    /// Aims to force their opponent to claim a winning set.
    ///
    /// Enforcer wins if the opponent is forced to claim all positions in at least
    /// one winning set.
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

/// A unique identifier for a player in the game.
///
/// Player IDs are simple numeric identifiers where:
/// - `0` represents the first player
/// - `1` represents the second player
///
/// These IDs are used throughout the game logic to track turns and ownership
/// of positions on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerId(u8);

impl PlayerId {
    /// Returns `true` if this is the ID of the first player (ID 0).
    pub fn is_first(&self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if this is the ID of the second player (ID 1).
    pub fn is_second(&self) -> bool {
        self.0 == 1
    }
}

impl From<u8> for PlayerId {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl std::fmt::Display for PlayerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Represents a player in the game with their ID and role.
///
/// Each player has a unique identifier and a role that defines their
/// objectives in the game. Players are created with specific roles
/// that determine what they need to achieve to win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Player {
    /// The unique identifier for this player.
    id: PlayerId,
    /// The role this player takes in the game (Maker, Breaker, Avoider, or Enforcer).
    role: PlayerRole,
}

impl Player {
    /// Returns the player's unique identifier.
    pub fn id(&self) -> PlayerId {
        self.id
    }

    /// Returns the player's role in the game.
    pub fn role(&self) -> PlayerRole {
        self.role
    }

    /// Creates a new player configured as the first player (ID 0) with the given role.
    pub fn new_first(role: PlayerRole) -> Self {
        Self { id: 0.into(), role }
    }

    /// Creates a new player configured as the second player (ID 1) with the given role.
    pub fn new_second(role: PlayerRole) -> Self {
        Self { id: 1.into(), role }
    }

    /// Creates a new player with a custom ID and the specified role.
    ///
    /// This is a lower-level constructor; prefer `new_first` or `new_second`
    /// when creating standard game players.
    pub fn new_player(id: PlayerId, role: PlayerRole) -> Self {
        Self { id, role }
    }
}

impl std::fmt::Display for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Player {} ({})", self.id.0, self.role)
    }
}
