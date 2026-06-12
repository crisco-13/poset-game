use std::collections::{HashMap, HashSet};

use thiserror::Error;

use crate::{
    game::{
        CollectionParseError,
        board::{BoardEvaluation, Position},
        rules::{Player, PlayerRole},
    },
    pattern::PatternEvaluator,
};

#[derive(Debug, Error)]
pub enum ExplicitSetsError {
    #[error(
        "Failed to create new ExplicitSets because not all positions of {0} are contained in the board"
    )]
    SetNotSubsetOfPoset(WinningSet),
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
    pub fn as_vec(&self) -> &Vec<WinningSet> {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn get_set(&self, id: &WinningSetId) -> Option<&WinningSet> {
        self.0.get(id.0)
    }

    fn set_ids_containing(&self, pos: &Position) -> impl Iterator<Item = WinningSetId> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, set)| set.contains_pos(pos))
            .map(|(i, _)| i.into())
    }
}

#[derive(Debug, Clone)]
pub struct ExplicitSetsState {
    discarded_sets: HashSet<WinningSetId>,
}

impl ExplicitSetsState {
    /// Returns an iterator over the ids of the sets that can still be claimed and contain
    /// a given position.
    fn achievable_set_ids_containing(
        &self,
        pos: &Position,
        winning_sets: &ExplicitSets,
    ) -> impl Iterator<Item = WinningSetId> {
        winning_sets
            .set_ids_containing(pos)
            .filter(|id| !self.is_set_discarded(id))
    }

    fn is_set_discarded(&self, set_id: &WinningSetId) -> bool {
        self.discarded_sets.contains(set_id)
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
        if state.discarded_sets.len() == self.len() {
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
        _player: Player,
        claimed_pos: &HashMap<Position, Player>,
        state: &mut ExplicitSetsState,
    ) {
        let sets_to_discard: Vec<WinningSetId> = state
            .achievable_set_ids_containing(&pos, self)
            .filter(|id| {
                !self
                    .get_set(id)
                    .expect("id must be valid because it originated from this collection")
                    .is_achievable(claimed_pos)
            })
            .collect();

        for id in sets_to_discard {
            state.discarded_sets.insert(id);
        }
    }

    fn init_state(&self) -> Self::State {
        ExplicitSetsState {
            discarded_sets: HashSet::new(),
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
#[derive(Debug, Clone, PartialEq)]
pub struct WinningSet(HashSet<Position>);

impl WinningSet {
    /// Returns the `WinningSet` as a `HashSet<Position>`.
    pub fn as_set(&self) -> &HashSet<Position> {
        &self.0
    }

    /// Returns and iterator over the [`Position`]s of a `WinningSet`.
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.0.iter()
    }

    fn contains_pos(&self, pos: &Position) -> bool {
        self.0.contains(pos)
    }

    /// Checks if a `WinningSet` can be claimed by some player.
    fn is_achievable(&self, claimed_pos: &HashMap<Position, Player>) -> bool {
        let mut owners = self.0.iter().filter_map(|pos| claimed_pos.get(pos));
        let Some(first) = owners.next() else {
            return true;
        };
        match first.role() {
            PlayerRole::Maker | PlayerRole::Avoider => owners.all(|pl| pl == first),
            PlayerRole::Breaker | PlayerRole::Enforcer => false,
        }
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
pub(crate) struct WinningSetId(usize);

impl From<usize> for WinningSetId {
    fn from(value: usize) -> Self {
        Self(value)
    }
}
