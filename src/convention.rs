use serde::{Deserialize, Serialize};

use crate::game::{
    GameResult,
    board::BoardEvaluation,
    rules::{Player, PlayerRole},
};

#[derive(Clone)]
pub struct StrongPositional;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameConvention {
    StrongPositional,
    MakerBreaker,
    AvoiderEnforcer,
}

impl GameConvention {
    pub fn game_result(
        &self,
        players: &[Player; 2],
        board_eval: BoardEvaluation,
    ) -> Option<GameResult> {
        match self {
            GameConvention::StrongPositional => match board_eval {
                BoardEvaluation::SetCompleted { owner } => Some(GameResult::Victory(owner)),
                BoardEvaluation::NoSetsRemain => Some(GameResult::Draw),
                _ => None,
            },
            GameConvention::MakerBreaker => match board_eval {
                BoardEvaluation::SetCompleted { owner } => match owner.role() {
                    PlayerRole::Maker => Some(GameResult::Victory(owner)),
                    _ => None,
                },
                BoardEvaluation::NoSetsRemain => {
                    let breaker = players
                        .iter()
                        .find(|pl| pl.role() == PlayerRole::Breaker)
                        .expect("there has to be a breaker in a Maker-Breaker game");
                    Some(GameResult::Victory(*breaker))
                }
                _ => None,
            },

            GameConvention::AvoiderEnforcer => match board_eval {
                BoardEvaluation::SetCompleted { owner } => match owner.role() {
                    PlayerRole::Avoider => {
                        let enforcer = players
                            .iter()
                            .find(|pl| pl.role() == PlayerRole::Enforcer)
                            .expect("there has to be an enforcer in an Avoider-Enforcer game");
                        Some(GameResult::Victory(*enforcer))
                    }
                    _ => None,
                },
                BoardEvaluation::NoSetsRemain => {
                    let avoider = players
                        .iter()
                        .find(|pl| pl.role() == PlayerRole::Avoider)
                        .expect("there has to be an avoider in an Avoider-Enforcer game");
                    Some(GameResult::Victory(*avoider))
                }
                _ => None,
            },
        }
    }

    pub fn validate_players(&self, player_roles: &[PlayerRole; 2]) -> bool {
        match self {
            GameConvention::StrongPositional => {
                player_roles.iter().all(|pr| pr == &PlayerRole::Maker)
            }
            GameConvention::MakerBreaker => matches!(
                player_roles,
                &[PlayerRole::Maker, PlayerRole::Breaker]
                    | &[PlayerRole::Breaker, PlayerRole::Maker]
            ),
            GameConvention::AvoiderEnforcer => matches!(
                player_roles,
                &[PlayerRole::Avoider, PlayerRole::Enforcer]
                    | &[PlayerRole::Enforcer, PlayerRole::Avoider]
            ),
        }
    }

    pub fn from_players(
        first_player_role: &PlayerRole,
        second_player_role: &PlayerRole,
    ) -> Option<Self> {
        match first_player_role {
            PlayerRole::Maker => match second_player_role {
                PlayerRole::Maker => Some(Self::StrongPositional),
                PlayerRole::Breaker => Some(Self::MakerBreaker),
                _ => None,
            },
            PlayerRole::Breaker => match second_player_role {
                PlayerRole::Maker => Some(Self::MakerBreaker),
                _ => None,
            },
            PlayerRole::Avoider => match second_player_role {
                PlayerRole::Enforcer => Some(Self::AvoiderEnforcer),
                _ => None,
            },
            PlayerRole::Enforcer => match second_player_role {
                PlayerRole::Avoider => Some(Self::AvoiderEnforcer),
                _ => None,
            },
        }
    }
}

impl Default for GameConvention {
    fn default() -> Self {
        Self::StrongPositional
    }
}
