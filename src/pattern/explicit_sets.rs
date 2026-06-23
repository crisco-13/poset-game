use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    game::{
        CollectionParseError, Game,
        board::{BoardEvaluation, Position},
        rules::{Player, PlayerId, PlayerRole},
    },
    pattern::PatternEvaluator,
};

/// Errors that can occur when constructing an [`ExplicitSets`] collection from a config.
#[derive(Debug, Error)]
pub enum ExplicitSetsError {
    /// A winning set contains a position that is not present in the board's poset.
    #[error(
        "Failed to create new ExplicitSets because not all positions of {0} are contained in the board"
    )]
    SetNotSubsetOfPoset(WinningSet),
    /// The configuration provided is empty (at least one winning set is required).
    #[error("Failed to create new ExplicitSets because the Config is empty")]
    EmptyConfig,
}

/// A struct that evaluates the ownership of winning sets by storing all the sets.
///
/// All of the winning sets in the collection should be non-empty, and the collection
/// should have at least one winning set.
///
/// Each set in the list is assigned an implicit [`WinningSetId`] (its index in the
/// collection). The order of sets is stable but otherwise semantically irrelevant.
#[derive(Debug, Clone)]
pub struct ExplicitSets(Vec<WinningSet>);

impl ExplicitSets {
    /// Returns a reference to the underlying vector of winning sets.
    pub fn as_vec(&self) -> &Vec<WinningSet> {
        &self.0
    }

    /// Returns the number of winning sets in this collection.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns an iterator over all winning sets that contain the given position.
    pub fn sets_containing(&self, pos: &Position) -> impl Iterator<Item = &WinningSet> {
        self.as_vec().iter().filter(|set| set.contains_pos(pos))
    }

    /// Returns a reference to the winning set identified by `id`, if it exists.
    pub fn get_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.0.get(id.index())
    }

    fn set_ids_containing(&self, pos: &Position) -> impl Iterator<Item = WinningSetId> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, set)| set.contains_pos(pos))
            .map(|(i, _)| i.into())
    }

    /// Returns the maximum number of positions among all winning sets.
    ///
    /// # Panics
    ///
    /// Panics if the collection is empty, but this should never happen because
    /// construction enforces at least one non-empty set.
    pub fn max_set_length(&self) -> usize {
        self.0
            .iter()
            .map(|s| s.0.len())
            .max()
            .expect("there has to be at least one non-empty set")
    }
}

/// The status of a winning set during a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetStatus {
    /// No player has claimed any position in this set.
    Empty,
    /// Multiple players have claimed positions in this set; it can no longer be won.
    Contested,
    /// Exactly one player owns some positions in the set, and no opponent has claimed
    /// any of its positions. The contained `u8` is the number of owned positions.
    PartiallyOwned(PlayerId, u8),
}

impl SetStatus {
    /// Returns `true` if the set is still completely unclaimed.
    pub fn is_empty(&self) -> bool {
        match self {
            SetStatus::Empty => true,
            SetStatus::Contested => false,
            SetStatus::PartiallyOwned(_, _) => false,
        }
    }

    /// Returns `true` if the set can still be completed by a player (i.e., it is not contested).
    pub fn is_achievable(&self) -> bool {
        match self {
            SetStatus::Empty => true,
            SetStatus::Contested => false,
            SetStatus::PartiallyOwned(_, _) => true,
        }
    }

    /// Returns `true` if the set is partially owned by the given player.
    pub fn is_partially_owned_by(&self, player_id: PlayerId) -> bool {
        match self {
            SetStatus::Empty => false,
            SetStatus::Contested => false,
            SetStatus::PartiallyOwned(id, _) => *id == player_id,
        }
    }

    /// Returns `true` if the set is either empty or already partially owned by the given player.
    pub fn is_achievable_by(&self, player_id: PlayerId) -> bool {
        self.is_empty() || self.is_partially_owned_by(player_id)
    }

    /// If the set is partially owned, returns the number of owned positions; otherwise `None`.
    pub fn positions_owned_count(&self) -> Option<u8> {
        match self {
            SetStatus::Empty => None,
            SetStatus::Contested => None,
            SetStatus::PartiallyOwned(_, count) => Some(*count),
        }
    }

    fn update_status_after_move(&mut self, player: &Player) {
        match self {
            SetStatus::Empty => match player.role() {
                PlayerRole::Maker => *self = SetStatus::PartiallyOwned(player.id(), 1),
                PlayerRole::Breaker => *self = SetStatus::Contested,
                PlayerRole::Avoider => *self = SetStatus::PartiallyOwned(player.id(), 1),
                PlayerRole::Enforcer => *self = SetStatus::Contested,
            },
            SetStatus::Contested => {}
            SetStatus::PartiallyOwned(player_id, n_pos) => {
                if *player_id == player.id() {
                    *n_pos += 1;
                } else {
                    *self = SetStatus::Contested
                }
            }
        }
    }
}

/// Holds the dynamic state of an [`ExplicitSets`] collection: the status of each winning set.
#[derive(Debug, Clone)]
pub struct ExplicitSetsState {
    set_statuses: Vec<SetStatus>,
}

impl ExplicitSetsState {
    /// Returns the status of the winning set with the given id, if it exists.
    pub fn get_set_status(&self, set_id: &WinningSetId) -> Option<&SetStatus> {
        self.set_statuses.get(set_id.index())
    }

    fn get_set_status_mut(&mut self, set_id: &WinningSetId) -> Option<&mut SetStatus> {
        self.set_statuses.get_mut(set_id.index())
    }

    /// Returns a reference to the internal vector of set statuses.
    pub fn set_statuses(&self) -> &Vec<SetStatus> {
        &self.set_statuses
    }

    /// Returns an iterator over the ids of all winning sets that are still achievable.
    pub fn achievable_set_ids(&self) -> impl Iterator<Item = WinningSetId> {
        self.set_statuses
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_achievable())
            .map(|(idx, _)| idx.into())
    }

    /// Returns an iterator over all winning sets that are still achievable.
    ///
    /// The winning set definitions are taken from the provided `winning_sets` collection.
    pub fn achievable_sets<'a>(
        &self,
        winning_sets: &'a ExplicitSets,
    ) -> impl Iterator<Item = &'a WinningSet> {
        winning_sets
            .0
            .iter()
            .enumerate()
            .filter(|(idx, _)| self.set_statuses[*idx].is_achievable())
            .map(|(_, s)| s)
    }

    /// Returns an iterator over the ids of all winning sets that are achievable by the given player.
    pub fn achievable_set_ids_for(
        &self,
        player_id: PlayerId,
    ) -> impl Iterator<Item = WinningSetId> {
        self.set_statuses
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.is_achievable_by(player_id))
            .map(|(idx, _)| idx.into())
    }

    /// Returns an iterator over all winning sets that are achievable by the given player.
    ///
    /// The winning set definitions are taken from the provided `winning_sets` collection.
    pub fn achievable_sets_for<'a>(
        &self,
        player_id: PlayerId,
        winning_sets: &'a ExplicitSets,
    ) -> impl Iterator<Item = &'a WinningSet> {
        self.set_statuses
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.is_achievable_by(player_id))
            .map(|(idx, _)| {
                winning_sets
                    .get_set(&idx.into())
                    .expect("id should be valid because it originates from here")
            })
    }

    /// Returns an iterator over the ids of the sets that can still be claimed and contain
    /// a given position.
    pub fn achievable_set_ids_containing(
        &self,
        pos: &Position,
        winning_sets: &ExplicitSets,
    ) -> impl Iterator<Item = WinningSetId> {
        winning_sets
            .set_ids_containing(pos)
            .filter(|id| self.get_set_status(id).expect("set id should be valid because it was derived from the winning sets collection").is_achievable())
    }

    /// Returns an iterator over the winning sets that are still achievable and contain the given position.
    pub fn achievable_sets_containing<'a>(
        &self,
        pos: &Position,
        winning_sets: &'a ExplicitSets,
    ) -> impl Iterator<Item = &'a WinningSet> {
        self.achievable_set_ids_containing(pos, winning_sets)
            .map(|id| {
                winning_sets
                    .get_set(&id)
                    .expect("id should be valid because it originates from here")
            })
    }

    /// Returns the number of winning sets that have become contested (discarded).
    pub fn discarded_sets_count(&self) -> usize {
        self.set_statuses
            .iter()
            .filter(|s| matches!(s, SetStatus::Contested))
            .count()
    }
}

impl PatternEvaluator for ExplicitSets {
    type State = ExplicitSetsState;
    type Config = Vec<WinningSet>;
    type Error = ExplicitSetsError;

    fn evaluate(
        &self,
        pos: Position,
        player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &Self::State,
    ) -> BoardEvaluation {
        // handle case where no sets can be claimed
        if state.set_statuses.iter().all(|s| !s.is_achievable()) {
            BoardEvaluation::NoSetsRemain
        } else {
            match player.role() {
                PlayerRole::Maker | PlayerRole::Avoider => {
                    if state.achievable_set_ids_containing(&pos, self).any(|id| {
                        self.get_set(&id)
                            .expect("id must be valid because it originated from this collection")
                            .owner(claimed_pos)
                            .is_some_and(|pl| pl == player)
                    }) {
                        BoardEvaluation::SetCompleted { owner: player }
                    } else {
                        BoardEvaluation::Ongoing
                    }
                }
                _ => BoardEvaluation::Ongoing,
            }
        }
    }

    fn update_state(
        &self,
        pos: Position,
        player: Player,
        _claimed_pos: &HashMap<Position, Player>,
        state: &mut ExplicitSetsState,
    ) {
        let set_ids: Vec<_> = state.achievable_set_ids_containing(&pos, self).collect();
        set_ids.iter().for_each(|id| {
            state
                .get_set_status_mut(id)
                .expect("set id should be valid because it was derived from the winning sets collection")
                .update_status_after_move(&player)
        });
    }

    fn init_state(&self) -> Self::State {
        let n_sets = self.0.len();
        ExplicitSetsState {
            set_statuses: vec![SetStatus::Empty; n_sets],
        }
    }

    fn build(
        config: Self::Config,
        poset: &crate::game::board::poset::Poset<Position>,
    ) -> Result<Self, Self::Error>
    where
        Self: Sized,
    {
        if config.is_empty() {
            Err(ExplicitSetsError::EmptyConfig)
        } else if let Some(set) = config
            .iter()
            .find(|s| !poset.contains_all_elements(s.positions()))
        {
            Err(ExplicitSetsError::SetNotSubsetOfPoset(set.clone()))
        } else {
            Ok(Self(config))
        }
    }
}

/// A set of positions that triggers a winning criteria when it is claimed.
///
/// A winning set cannot be empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WinningSet(HashSet<Position>);

impl WinningSet {
    /// Returns the `WinningSet` as a `HashSet<Position>`.
    pub fn as_set(&self) -> &HashSet<Position> {
        &self.0
    }

    /// Returns an iterator over the [`Position`]s of a `WinningSet`.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.0.iter()
    }

    /// Returns `true` if the set contains the given position.
    pub fn contains_pos(&self, pos: &Position) -> bool {
        self.0.contains(pos)
    }

    /// Returns the player that has claimed all the positions of a `WinningSet` if there is one.
    fn owner(&self, claimed_pos: &HashMap<Position, Player>) -> Option<Player> {
        let mut potential_owners = self.0.iter().map(|pos| claimed_pos.get(pos));

        let first = potential_owners
            .next()
            .expect("iterator should not be empty because winning set should not be empty");

        match first {
            Some(player) => match player.role() {
                PlayerRole::Maker | PlayerRole::Avoider => {
                    if potential_owners.all(|o| o == Some(player)) {
                        Some(*player)
                    } else {
                        None
                    }
                }
                PlayerRole::Breaker | PlayerRole::Enforcer => None,
            },
            None => None,
        }
    }
}

/// Fallible conversion from a `HashSet<Position>`.
///
/// Fails with [`CollectionParseError::EmptyCollection`] if the set is empty.
impl TryFrom<HashSet<Position>> for WinningSet {
    type Error = CollectionParseError;

    fn try_from(value: HashSet<Position>) -> Result<Self, Self::Error> {
        if value.is_empty() {
            Err(Self::Error::EmptyCollection {
                collection_name: String::from("WinningSet"),
            })
        } else {
            Ok(Self(value))
        }
    }
}

impl std::fmt::Display for WinningSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Set with positions: {{")?;
        let mut first = true;
        for pos in self.positions() {
            if !first {
                write!(f, ", ")?;
            }
            first = false;
            write!(f, "{}", pos)?;
        }
        write!(f, "}}")
    }
}

/// A helper struct to keep track of the `WinningSet`s in an `ExplicitSets` struct.
///
/// These ids assume that the corresponding `ExplicitSets` struct is not modified after
/// creation, and are only valid for the lifetime of that struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WinningSetId(usize);

impl WinningSetId {
    /// Returns the underlying index of this id.
    pub fn index(&self) -> usize {
        self.0
    }

    /// Retrieves the current status of the winning set identified by this id from the given state.
    pub fn status(&self, state: &ExplicitSetsState) -> Option<SetStatus> {
        state.set_statuses.get(self.0).copied()
    }
}

impl From<usize> for WinningSetId {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl Game<ExplicitSets> {
    /// Returns an iterator over the ids of all winning sets that are still achievable by the given player.
    pub fn achievable_set_ids_for(
        &self,
        player_id: PlayerId,
    ) -> impl Iterator<Item = WinningSetId> {
        self.state()
            .pattern_eval()
            .achievable_set_ids_for(player_id)
    }
}
