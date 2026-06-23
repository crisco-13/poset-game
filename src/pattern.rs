use std::collections::HashMap;

use crate::game::{
    board::{BoardEvaluation, Position, poset::Poset},
    rules::Player,
};

pub mod explicit_sets;
pub mod fixed_connection;

/// A trait to evaluate the ownership of a game's winning sets.
///
/// A winning set is any configuration of [`Position`]s in a [`GameBoard`] that triggers a
/// winning criteria when it is claimed. A `PatternEvaluator` checks for claims of ownership
/// of a winning set.
pub trait PatternEvaluator {
    type State;
    type Config;
    type Error: std::error::Error;

    fn build(config: Self::Config, poset: &Poset<Position>) -> Result<Self, Self::Error>
    where
        Self: Sized;

    fn evaluate(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &Self::State,
    ) -> BoardEvaluation;

    fn update_state(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &mut Self::State,
    );

    fn init_state(&self) -> Self::State;
}
