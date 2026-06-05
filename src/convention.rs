use crate::game::{
    GameResult,
    board::BoardEvaluation,
    rules::{Player, PlayerRole},
};

#[derive(Clone)]
pub struct StrongPositional;

impl GameConvention for StrongPositional {
    fn game_result(
        &self,
        _players: &[Player; 2],
        board_eval: BoardEvaluation,
    ) -> Option<GameResult> {
        match board_eval {
            BoardEvaluation::SetCompleted { owner } => Some(GameResult::Victory(owner)),
            BoardEvaluation::NoSetsRemain => Some(GameResult::Draw),
            _ => None,
        }
    }

    fn validate_players(&self, player_roles: &[PlayerRole; 2]) -> bool {
        player_roles.iter().all(|pr| pr == &PlayerRole::Maker)
    }
}

#[derive(Clone)]
pub struct MakerBreaker;

impl GameConvention for MakerBreaker {
    fn game_result(
        &self,
        players: &[Player; 2],
        board_eval: BoardEvaluation,
    ) -> Option<GameResult> {
        match board_eval {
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
        }
    }

    fn validate_players(&self, player_roles: &[PlayerRole; 2]) -> bool {
        matches!(
            player_roles,
            &[PlayerRole::Maker, PlayerRole::Breaker] | &[PlayerRole::Breaker, PlayerRole::Maker]
        )
    }
}

#[derive(Clone)]
pub struct AvoiderEnforcer;

impl GameConvention for AvoiderEnforcer {
    fn game_result(
        &self,
        players: &[Player; 2],
        board_eval: BoardEvaluation,
    ) -> Option<GameResult> {
        match board_eval {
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
        }
    }

    fn validate_players(&self, player_roles: &[PlayerRole; 2]) -> bool {
        matches!(
            player_roles,
            &[PlayerRole::Avoider, PlayerRole::Enforcer]
                | &[PlayerRole::Enforcer, PlayerRole::Avoider]
        )
    }
}

pub trait GameConvention: Clone {
    fn game_result(&self, players: &[Player; 2], board_eval: BoardEvaluation)
    -> Option<GameResult>;

    fn validate_players(&self, player_roles: &[PlayerRole; 2]) -> bool;
}
