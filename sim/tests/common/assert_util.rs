//! Comparisons for log-weights and play records.

use sim::{CellId, CellPartition, CellTable, PlayerId, PlayerMask, RosterId, Run, TalkAction};

pub const WEIGHT_TOLERANCE: f64 = 1e-12;

pub fn assert_rational(actual: f64, numer: i64, denom: i64, what: &str) {
    assert!(denom != 0, "{what}: zero denominator");
    let expected = numer as f64 / denom as f64;
    assert!(
        (actual - expected).abs() <= WEIGHT_TOLERANCE,
        "{what}: got {actual}, expected {numer}/{denom} ({expected})"
    );
}

pub fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= WEIGHT_TOLERANCE,
        "{what}: got {actual}, expected {expected}"
    );
}

pub fn assert_neg_infinity(value: f64, what: &str) {
    assert!(
        value.is_infinite() && value.is_sign_negative(),
        "{what}: got {value}, expected NEG_INFINITY"
    );
}

pub fn assert_weight(
    table: &CellTable,
    player: PlayerId,
    roster: RosterId,
    numer: i64,
    denom: i64,
) {
    let what = format!("player {} roster {}", player.0, roster.0);
    if numer == 0 {
        assert_neg_infinity(
            table.log_weight(player, roster),
            &format!("{what} log-weight"),
        );
        let weight = table.weight(player, roster);
        assert!(
            weight == 0.0,
            "{what}: dropped weight must be exact 0, got {weight}"
        );
    } else {
        assert_rational(table.weight(player, roster), numer, denom, &what);
    }
}

pub fn support_ids(
    table: &CellTable,
    cells: &CellPartition,
    player: PlayerId,
    cell: CellId,
) -> Vec<u32> {
    table
        .positive_support(cells, player, cell)
        .iter()
        .map(|roster| roster.0)
        .collect()
}

pub fn assert_support(
    table: &CellTable,
    cells: &CellPartition,
    player: PlayerId,
    cell: CellId,
    expected: &[u32],
) {
    assert_eq!(
        support_ids(table, cells, player, cell),
        expected,
        "player {} cell {} support",
        player.0,
        cell.0
    );
}

/// Roster, prefix, silent run, variant, round log, execution, murder, and score.
pub fn run_summary(run: &Run) -> String {
    match run {
        Run::Completed(play) => format!(
            "Completed roster {} prefix [{}] round_log [{}] executed {:?} murdered {:?} alive {:#b} score {}",
            play.roster.0,
            format_statements(&play.prefix.0),
            format_rounds(&play.round_log),
            play.executed.map(|player| player.0),
            play.murdered.map(|player| player.0),
            play.alive.0,
            play.score,
        ),
        Run::Capped(play) => format!(
            "Capped roster {} prefix [{}] silent_run {} round_log [{}]",
            play.roster.0,
            format_statements(&play.prefix.0),
            play.silent_run,
            format_rounds(&play.round_log),
        ),
    }
}

/// Cells whose `model_failed` flag is set, in ascending cell id.
pub fn failed_cells(table: &CellTable, cells: &CellPartition, player: PlayerId) -> Vec<u32> {
    (0..cells.cell_obs[player.0 as usize].len())
        .filter(|cell| table.model_failed(player, CellId(*cell as u32)))
        .map(|cell| cell as u32)
        .collect()
}

fn format_statements(statements: &[sim::Statement]) -> String {
    if statements.is_empty() {
        return "[]".to_string();
    }
    statements
        .iter()
        .map(|statement| match statement {
            sim::Statement::Silence => "Silence".to_string(),
            sim::Statement::Said { player, message } => {
                format!("Said({}, {})", player.0, message.0)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_rounds(rounds: &[Vec<TalkAction>]) -> String {
    rounds
        .iter()
        .map(|round| {
            round
                .iter()
                .map(|action| match action {
                    TalkAction::Silence => "-".to_string(),
                    TalkAction::Say(message) => format!("s{}", message.0),
                })
                .collect::<Vec<_>>()
                .join("")
        })
        .collect::<Vec<_>>()
        .join("|")
}

pub fn mask_of(seats: &[u16]) -> PlayerMask {
    let mut mask = PlayerMask(0);
    for seat in seats {
        mask.insert(PlayerId(*seat));
    }
    mask
}

pub fn living_after(
    player_count: usize,
    executed: Option<PlayerId>,
    murdered: Option<PlayerId>,
) -> PlayerMask {
    let mut alive = PlayerMask::full(player_count);
    if let Some(player) = executed {
        alive.remove(player);
    }
    if let Some(player) = murdered {
        alive.remove(player);
    }
    alive
}
