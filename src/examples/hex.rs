use std::collections::HashMap;

use crate::{
    convention::GameConvention,
    game::{
        Game,
        board::{GameBoard, Position, poset::Poset},
        rules::{Player, PlayerRole},
    },
    pattern::fixed_connection::{FixedConnection, FixedConnectionConfig},
};

/// Creates a standard Hex game on an `size × size` board.
///
/// Player A (left‑to‑right) and Player B (top‑to‑bottom) are both Makers.
/// The board is a flat antichain (all positions available from the start).
///
/// # Panics
///
/// Panics if `size == 0` or if the internal construction fails (which indicates a bug).
pub fn hex(size: usize) -> Game<FixedConnection> {
    assert!(size > 0, "Hex board size must be positive");

    let n = size;
    let n_cells = n * n;

    let elements = (0..n_cells).map(Position::from);
    let poset = Poset::from_elements(elements);

    let player_a = Player::A(PlayerRole::Maker);
    let player_b = Player::B(PlayerRole::Maker);

    let left_virtual = Position::from(n_cells);
    let right_virtual = Position::from(n_cells + 1);
    let top_virtual = Position::from(n_cells + 2);
    let bottom_virtual = Position::from(n_cells + 3);

    let mut terminal_nodes = HashMap::new();
    terminal_nodes.insert(
        player_a,
        [left_virtual, right_virtual].into_iter().collect(),
    );
    terminal_nodes.insert(
        player_b,
        [top_virtual, bottom_virtual].into_iter().collect(),
    );

    let mut edges = Vec::new();

    for r in 0..n {
        for c in 0..n {
            let idx = r * n + c;
            let pos = Position::from(idx);

            if r > 0 {
                let nb = (r - 1) * n + c;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
            if r > 0 && c + 1 < n {
                let nb = (r - 1) * n + c + 1;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
            if c > 0 {
                let nb = r * n + c - 1;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
            if c + 1 < n {
                let nb = r * n + c + 1;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
            if r + 1 < n && c > 0 {
                let nb = (r + 1) * n + c - 1;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
            if r + 1 < n {
                let nb = (r + 1) * n + c;
                if nb > idx {
                    edges.push((pos, Position::from(nb)));
                }
            }
        }
    }

    for r in 0..n {
        edges.push((left_virtual, Position::from(r * n)));
        edges.push((right_virtual, Position::from(r * n + (n - 1))));
    }
    for c in 0..n {
        edges.push((top_virtual, Position::from(c))); // top row
        edges.push((bottom_virtual, Position::from((n - 1) * n + c)));
    }

    let fixed_conn_config = FixedConnectionConfig::new(terminal_nodes, edges);

    let board = GameBoard::new(fixed_conn_config, poset).expect("Hex board should be valid");

    Game::new_with_board(
        board,
        GameConvention::StrongPositional,
        PlayerRole::Maker,
        PlayerRole::Maker,
    )
    .expect("Hex game valid")
}

#[cfg(test)]
mod tests {
    use crate::game::{GameResult, MoveSequence};

    #[test]
    fn test_simple_hex_win() {
        use crate::examples::hex::hex;
        let size = 11;
        let mut hex = hex(size);
        let players = *hex.players();

        let moves = [
            0, 12, 1, 13, 2, 14, 3, 15, 4, 16, 5, 17, 6, 18, 7, 19, 8, 20, 9, 21, 10,
        ]
        .map(|i| i.into());

        let move_sequence = MoveSequence::from_alternating_positions(players[0], players[1], moves);

        hex.apply_move_sequence(&move_sequence).unwrap();

        assert_eq!(hex.result(), Some(GameResult::Victory(players[0])))
    }
}
