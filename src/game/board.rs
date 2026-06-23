use crate::{
    game::{GameError, Player},
    pattern::PatternEvaluator,
};
use poset::Poset;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod poset;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardEvaluation {
    SetCompleted { owner: Player },
    NoSetsRemain,
    Ongoing,
}

#[derive(Debug, Error)]
pub enum GameBoardError {
    #[error("Failed to build GameBoard because its poset is empty")]
    EmptyPoset,
    #[error(
        "Failed to build GameBoard because the PatternEvaluator is not compatible with the board's poset:\n{0}"
    )]
    IncompatibleEvaluator(String),
}

#[derive(Debug, Clone)]
pub struct GameBoard<P: PatternEvaluator> {
    pub(super) poset: Poset<Position>,
    pub(super) pattern_evaluator: P,
}

impl<P: PatternEvaluator> GameBoard<P> {
    pub fn new(
        evaluator_config: P::Config,
        poset: Poset<Position>,
    ) -> Result<Self, GameBoardError> {
        if poset.is_empty() {
            Err(GameBoardError::EmptyPoset)
        } else {
            let pattern_evaluator = P::build(evaluator_config, &poset)
                .map_err(|err| GameBoardError::IncompatibleEvaluator(err.to_string()))?;

            Ok(Self {
                poset,
                pattern_evaluator,
            })
        }
    }

    /// Returns a reference to the pattern evaluator.
    ///
    /// This allows callers to query the evaluator's state or perform
    /// additional pattern checks outside the board's public interface.
    pub fn evaluator(&self) -> &P {
        &self.pattern_evaluator
    }

    /// Checks if a [`Position`] belongs in the board.
    pub fn contains_position(&self, pos: &Position) -> bool {
        self.poset.contains_element(pos)
    }

    /// Returns an iterator over all positions on the board.
    ///
    /// The iteration order is not guaranteed and may vary between implementations.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.poset.elements()
    }

    /// Returns the positions that are available to play on an empty board.
    pub fn starting_positions(&self) -> impl Iterator<Item = &Position> {
        self.poset.minimal_elements()
    }

    /// Returns the positions covered (i.e. the predecessors) of a given position.
    ///
    /// If there are no predecessors it returns an empty iterator. Returns an error if the
    /// position is not in the poset.
    pub fn positions_covered(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .covered_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    /// Returns the positions covering (i.e. the succesors) of a given position.
    ///
    /// If there are no successors it returns an empty iterator. Returns an error if the
    /// position is not in the poset.
    pub fn positions_covering(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .cover_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    /// Returns the poset that defines the `GameBoard`.
    pub fn poset(&self) -> &Poset<Position> {
        &self.poset
    }
}

/// A position in the game’s poset, represented as a unique index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Position(usize);

impl Position {
    pub fn index(&self) -> usize {
        self.0
    }
}

impl From<usize> for Position {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
