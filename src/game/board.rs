use crate::{
    game::{GameError, Player},
    pattern::PatternEvaluator,
};
use poset::Poset;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod poset;

/// Represents the current state of a board evaluation.
///
/// This enum captures the possible outcomes when evaluating a game board state,
/// indicating whether a player has completed a winning set, no sets remain available,
/// or the game is still in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardEvaluation {
    /// A player has claimed all the positions a winning set on the board.
    SetCompleted { owner: Player },
    /// No more sets can be claimed on the current board.
    NoSetsRemain,
    /// The game can continue with more moves available.
    Ongoing,
}

/// Errors that can occur when constructing or interacting with a [`GameBoard`].
#[derive(Debug, Error)]
pub enum GameBoardError {
    /// The provided poset contains no elements, making it invalid for gameplay.
    #[error("Failed to build GameBoard because its poset is empty")]
    EmptyPoset,
    /// The pattern evaluator cannot operate on the given poset structure.
    #[error(
        "Failed to build GameBoard because the PatternEvaluator is not compatible with the board's poset:\n{0}"
    )]
    IncompatibleEvaluator(String),
}

/// A game board defined by a partially ordered set (poset) of positions.
///
/// `GameBoard` represents the spatial structure of the game as a poset, where each
/// element is a [`Position`] that players can claim; a position can be claimed only
/// when it has not been claimed and all positions that are less than it have been claimed.
/// The board delegates pattern detection and evaluation to a generic [`PatternEvaluator`]
/// implementation.
///
/// # Type Parameters
/// - `P`: A type implementing [`PatternEvaluator`] that defines how patterns are
///   detected and evaluated on this board.
#[derive(Debug, Clone)]
pub struct GameBoard<P: PatternEvaluator> {
    /// The partially ordered set defining board positions and their relationships.
    pub(super) poset: Poset<Position>,
    /// The pattern evaluator responsible for detecting winning sets completion.
    pub(super) pattern_evaluator: P,
}

impl<P: PatternEvaluator> GameBoard<P> {
    /// Creates a new `GameBoard` with the given poset and evaluator configuration.
    ///
    /// # Arguments
    /// * `evaluator_config` - A configuration structure for the pattern evaluator.
    /// * `poset` - The partially ordered set defining the board's structure.
    ///
    /// # Errors
    /// Returns [`GameBoardError::EmptyPoset`] if `poset` contains no elements.
    /// Returns [`GameBoardError::IncompatibleEvaluator`] if the evaluator cannot
    /// be initialized with the given poset.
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

    /// Checks whether a given [`Position`] exists on the board.
    ///
    /// Returns `true` if the position is part of the board's poset, `false` otherwise.
    pub fn contains_position(&self, pos: &Position) -> bool {
        self.poset.contains_element(pos)
    }

    /// Returns an iterator over all positions on the board.
    ///
    /// The iteration order is not guaranteed and may vary between implementations.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.poset.elements()
    }

    /// Returns an iterator over positions available as starting moves on an empty board.
    ///
    /// These are the minimal elements of the poset, meaning positions with no predecessors.
    pub fn starting_positions(&self) -> impl Iterator<Item = &Position> {
        self.poset.minimal_elements()
    }

    /// Returns an iterator over positions that are immediately covered by a given position.
    ///
    /// In poset terms, this returns the set of elements that are directly less than `pos`
    /// (i.e., `x < pos` with no element between them).
    ///
    /// If `pos` has no predecessors, the iterator will be empty.
    ///
    /// # Errors
    /// Returns [`GameError::PositionNotFound`] if `pos` does not exist on the board.
    pub fn positions_covered(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .covered_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    /// Returns an iterator over positions that immediately cover (succeed) a given position.
    ///
    /// In poset terms, this returns the set of elements that are directly greater than `pos`
    /// (i.e., `pos < x` with no element between them).
    ///
    /// If `pos` has no successors,
    /// the iterator will be empty.
    ///
    /// # Errors
    /// Returns [`GameError::PositionNotFound`] if `pos` does not exist on the board.
    pub fn positions_covering(
        &self,
        pos: &Position,
    ) -> Result<impl Iterator<Item = &Position>, GameError> {
        self.poset
            .cover_set(pos)
            .ok_or(GameError::PositionNotFound(*pos))
    }

    /// Returns a reference to the underlying poset.
    ///
    /// This provides low-level access to the poset structure for advanced use cases
    /// such as custom traversal algorithms or debugging.
    pub fn poset(&self) -> &Poset<Position> {
        &self.poset
    }
}

/// A position in the game board, represented as a unique numeric index.
///
/// `Position` is a lightweight wrapper around `usize` that provides type safety
/// and prevents confusion with other numeric identifiers. It implements standard
/// traits for comparison, hashing, and serialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Position(usize);

impl Position {
    /// Returns the underlying numeric index of the position.
    pub fn index(&self) -> usize {
        self.0
    }
}

impl From<usize> for Position {
    /// Creates a `Position` from a numeric index.
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl std::fmt::Display for Position {
    /// Formats the position as its numeric index.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
