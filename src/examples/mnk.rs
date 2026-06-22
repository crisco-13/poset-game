use std::collections::HashSet;

use crate::{
    convention::GameConvention,
    game::{
        Game,
        board::{GameBoard, Position, poset::Poset},
        rules::PlayerRole,
    },
    pattern::explicit_sets::{ExplicitSets, WinningSet},
};

pub fn m_n_k_board(m: usize, n: usize, k: usize, gravity: bool) -> GameBoard<ExplicitSets> {
    let poset = if gravity {
        let covers = (0..m * n.saturating_sub(1)).map(|i| (i.into(), (i + m).into()));
        Poset::from_covers_unchecked(covers)
    } else {
        let elements = (0..m * n).map(|e| e.into());
        Poset::from_elements(elements)
    };

    let horizontal_sets = (0..n).flat_map(|row| {
        (0..(m.saturating_sub(k) + 1)).map(move |i| {
            WinningSet::try_from(HashSet::from_iter(
                (0..k).map(|j| Position::from(m * row + i + j)),
            ))
            .unwrap()
        })
    });
    let vertical_sets = (0..m).flat_map(|col| {
        (0..(n.saturating_sub(k) + 1)).map(move |i| {
            WinningSet::try_from(HashSet::from_iter(
                (0..k).map(|j| Position::from(m * (i + j) + col)),
            ))
            .unwrap()
        })
    });
    let diagonal_sets = (0..n.saturating_sub(k) + 1)
        .flat_map(|row| {
            (0..(m.saturating_sub(k) + 1)).map(move |col| {
                WinningSet::try_from(HashSet::from_iter(
                    (0..k).map(|j| Position::from(m * (row + j) + col + j)),
                ))
                .unwrap()
            })
        })
        .chain((0..n.saturating_sub(k) + 1).flat_map(|row| {
            (m.saturating_sub(k)..m).map(move |col| {
                WinningSet::try_from(HashSet::from_iter(
                    (0..k).map(|j| Position::from(m * (row + j) + col - j)),
                ))
                .unwrap()
            })
        }));

    let winning_sets = Vec::from_iter(horizontal_sets.chain(vertical_sets).chain(diagonal_sets));

    GameBoard::new(winning_sets, poset).expect("(m, n, k)-game board should be valid")

    // let winning_sets = ExplicitSets::try_from(Vec::from_iter(
    //     horizontal_sets.chain(vertical_sets).chain(diagonal_sets),
    // ))
    // .unwrap();

    // let pattern_eval = ExplicitSets::new(winning_sets, &poset).unwrap();

    // (poset, pattern_eval)
}

/// Creates a new `Game` with the rules of an (m, n, k)-game, with the option to add gravity.
pub fn m_n_k_strong(m: usize, n: usize, k: usize, gravity: bool) -> Game<ExplicitSets> {
    let board = m_n_k_board(m, n, k, gravity);

    Game::new_with_board(
        board,
        GameConvention::StrongPositional,
        PlayerRole::Maker,
        PlayerRole::Maker,
    )
    .expect("(m, n, k)-game must be valid")
}

#[cfg(test)]
mod tests {
    use crate::{
        examples::mnk::m_n_k_strong,
        game::{GameResult, MoveSequence},
    };

    #[test]
    fn test_simple_connect_four_win() {
        let (m, n, k) = (7, 6, 4);
        let mut connect_four = m_n_k_strong(m, n, k, true);
        let players = *connect_four.players();

        let moves = [0, 7, 1, 8, 2, 9, 3].map(|i| i.into());
        let move_sequence = MoveSequence::from_alternating_positions(players[0], players[1], moves);

        connect_four.apply_move_sequence(&move_sequence).unwrap();

        assert_eq!(connect_four.result(), Some(GameResult::Victory(players[0])))
    }
}
