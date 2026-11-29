//! Instinct's combat move, checked by the search.
//!
//! Instinct decides a fight move in one forward pass, with no lookahead, and
//! it was trained on v0.111.0: it can miscount a lethal, swing at an enemy it
//! cannot kill this turn, or ignore a Dread dominion it never saw. The search
//! computes the rules exactly but judges the far future poorly. So Instinct
//! keeps the move unless the search shows, by a clear and statistically
//! sound margin, that its own best move is better.
//!
//! The search's ranking rows are not used for the comparison: a move the
//! search visited little reads pessimistic (its mean carries the exploratory
//! continuations). Both moves are priced afresh with a forced-root search of
//! the same budget instead ([`sts2_wire::emit::mcts::score_action_forced`]).

use serde_json::Value;

use crate::combat_mirror::Mirrored;
use crate::search::RecommendConfig;

/// Win-chance points (as a fraction) the search's move must gain: above
/// the 5-6 points two forced searches of one move can differ by.
pub const WIN_MARGIN: f64 = 0.10;
/// Mean final HP the search's move must save, at no real win-chance cost.
pub const HP_MARGIN: f64 = 5.0;
/// Win-chance the HP rule may give up and still call the move better.
pub const HP_RULE_MAX_WIN_LOSS: f64 = 0.01;
/// Standard errors (of the difference) a gap must clear.
pub const SE_MULT: f64 = 2.0;
/// Floor of each forced-root search's simulations.
pub const MIN_SIMS: u32 = 1000;
/// The forced-root budget: this share of the decision's simulations.
pub const SIMS_DIVISOR: u32 = 3;

/// The keys that tell two bridge moves apart.
const MOVE_KEYS: [&str; 6] = [
    "action",
    "card_index",
    "target_index",
    "slot",
    "ally_index",
    "index",
];

/// Whether a bridge move drinks a potion.
#[must_use]
pub fn is_potion(m: &Value) -> bool {
    matches!(
        m.get("action").and_then(Value::as_str),
        Some("potion" | "drink_potion")
    )
}

/// Whether two bridge moves (`advice.best`) are the same move.
#[must_use]
pub fn same_move(a: &Value, b: &Value) -> bool {
    MOVE_KEYS.iter().all(|k| {
        let (x, y) = (a.get(*k), b.get(*k));
        x.filter(|v| !v.is_null()) == y.filter(|v| !v.is_null())
    })
}

/// One forced-root row's statistics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    pub p_win: f64,
    pub visits: f64,
    pub mean_hp: Option<f64>,
    pub hp_sd: Option<f64>,
    pub hp_n: f64,
}

impl Score {
    /// The statistics of a `score_action_forced` row.
    #[must_use]
    pub fn of(row: &Value) -> Option<Self> {
        let visits = row.get("visits")?.as_f64()?;
        if visits <= 0.0 {
            return None;
        }
        Some(Self {
            p_win: row.get("p_win")?.as_f64()?.clamp(0.0, 1.0),
            visits,
            mean_hp: row.get("mean_final_hp").and_then(Value::as_f64),
            hp_sd: row.get("hp_sd").and_then(Value::as_f64),
            hp_n: row.get("hp_n").and_then(Value::as_f64).unwrap_or(0.0),
        })
    }
}

/// What the check decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// Instinct's move stands.
    Keep,
    /// The search's move is clearly better: by `win` win chance (fraction)
    /// and `hp` mean final HP.
    Override { win: f64, hp: Option<f64> },
}

/// Compare Instinct's move with the search's, both priced alike.
/// `allow_hp_rule` false: only a win-chance gap can override (the search's
/// move drinks a potion: the fight's HP is no measure of what a potion kept
/// for an elite or the boss is worth, which Instinct prices and the search
/// does not).
#[must_use]
pub fn judge(instinct: &Score, search: &Score, allow_hp_rule: bool) -> Verdict {
    let win = search.p_win - instinct.p_win;
    let var = |s: &Score| s.p_win * (1.0 - s.p_win) / s.visits;
    let win_se = (var(instinct) + var(search)).sqrt();
    let hp = match (search.mean_hp, instinct.mean_hp) {
        (Some(a), Some(b)) => Some(a - b),
        _ => None,
    };
    let hp_se = match (search.hp_sd, instinct.hp_sd) {
        (Some(a), Some(b)) if search.hp_n > 0.0 && instinct.hp_n > 0.0 => {
            Some((a * a / search.hp_n + b * b / instinct.hp_n).sqrt())
        }
        _ => None,
    };
    let by_win = win >= WIN_MARGIN && win >= SE_MULT * win_se;
    let by_hp = allow_hp_rule
        && win >= -HP_RULE_MAX_WIN_LOSS
        && match (hp, hp_se) {
            (Some(d), Some(se)) => d >= HP_MARGIN && d >= SE_MULT * se,
            _ => false,
        };
    if by_win || by_hp {
        Verdict::Override { win, hp }
    } else {
        Verdict::Keep
    }
}

/// The forced-root budget for a decision of `sims` simulations.
#[must_use]
pub fn check_sims(sims: u32) -> u32 {
    (sims / SIMS_DIVISOR).max(MIN_SIMS)
}

/// Price `instinct` and `search` (bridge moves) on `fight` with one
/// forced-root search each, the two run side by side.
///
/// # Errors
///
/// A move the engine cannot decode, a config the search refuses, or a move
/// that is not a root action of the fight.
pub fn price_pair(
    fight: &Mirrored,
    cfg: &RecommendConfig,
    sims: u32,
    instinct: &Value,
    search: &Value,
) -> Result<(Score, Score), String> {
    let a = crate::mirror_state::parse_bridge_action(instinct)?;
    let b = crate::mirror_state::parse_bridge_action(search)?;
    let params = RecommendConfig {
        sims,
        threads: 1,
        c_puct: None,
        fair: false,
        common_random_numbers: false,
        ..cfg.clone()
    }
    .params()?;
    let state = &fight.state;
    let (ra, rb) = std::thread::scope(|s| {
        let ha = s.spawn(|| sts2_wire::emit::mcts::score_action_forced(state, &params, &a));
        let rb = sts2_wire::emit::mcts::score_action_forced(state, &params, &b);
        (ha.join().ok().flatten(), rb)
    });
    let score = |r: Option<Value>, who: &str| {
        r.as_ref()
            .and_then(Score::of)
            .ok_or_else(|| format!("the {who} move is not a root action of the fight"))
    };
    Ok((score(ra, "Instinct")?, score(rb, "search")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(p: f64, hp: f64) -> Score {
        Score {
            p_win: p,
            visits: 4000.0,
            mean_hp: Some(hp),
            hp_sd: Some(8.0),
            hp_n: 4000.0,
        }
    }

    #[test]
    fn moves_compare_by_their_keys_only() {
        let a = json!({"action": "play", "card_index": 2, "target_index": 0, "label": "x"});
        let b = json!({"action": "play", "card_index": 2, "target_index": 0, "label": "y"});
        let c = json!({"action": "play", "card_index": 2, "target_index": 1});
        let d = json!({"action": "play", "card_index": 2, "target_index": null});
        let e = json!({"action": "play", "card_index": 2});
        assert!(same_move(&a, &b));
        assert!(!same_move(&a, &c));
        assert!(same_move(&d, &e));
    }

    #[test]
    fn a_clear_win_chance_gap_overrides() {
        assert!(matches!(
            judge(&s(0.60, 10.0), &s(0.72, 10.0), true),
            Verdict::Override { .. }
        ));
    }

    #[test]
    fn a_small_gap_keeps_instinct() {
        assert_eq!(judge(&s(0.60, 10.0), &s(0.65, 12.0), true), Verdict::Keep);
    }

    #[test]
    fn a_gap_inside_the_noise_keeps_instinct() {
        let mut a = s(0.50, 10.0);
        let mut b = s(0.60, 10.0);
        a.visits = 60.0;
        b.visits = 60.0;
        assert_eq!(judge(&a, &b, true), Verdict::Keep);
    }

    #[test]
    fn saving_hp_at_no_win_chance_cost_overrides() {
        assert!(matches!(
            judge(&s(0.95, 20.0), &s(0.95, 27.0), true),
            Verdict::Override { .. }
        ));
        // ...nor when the search's move is a potion.
        assert_eq!(judge(&s(0.95, 20.0), &s(0.95, 27.0), false), Verdict::Keep);
        // ...but not when the HP costs real win chance.
        assert_eq!(judge(&s(0.95, 20.0), &s(0.92, 27.0), true), Verdict::Keep);
    }

    #[test]
    fn the_check_budget_has_a_floor() {
        assert_eq!(check_sims(12000), 4000);
        assert_eq!(check_sims(600), MIN_SIMS);
    }
}
