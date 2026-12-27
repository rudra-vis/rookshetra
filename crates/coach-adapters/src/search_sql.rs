//! The SQL of a search (Step 10h). Each kind of filter is one arm of `fragment`; the words of one
//! kind are joined with OR, the kinds with AND. Values are never pasted into the text: every one is
//! a `?` with a bound value in `Bind`s.
//!
//! The query reads `games g` and `game_stats s` (the same aliases as the card query).

use coach_core::model::Color;
use coach_core::search::{Filter, ResultWord, SearchQuery, Sort};

/// One value to bind, in the order its `?` appears.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Bind {
    Text(String),
    Int(i64),
    Real(f64),
}

/// A `WHERE` part ("1 = 1" when nothing is filtered) and its values.
pub(crate) struct Where {
    pub sql: String,
    pub binds: Vec<Bind>,
    /// The `ORDER BY` list of the search's sort (Step 10ab).
    pub order: String,
}

/// The side the user played, for the accuracy and the opponent: the SQL column of each.
const MY_ACCURACY: &str =
    "(CASE g.my_color WHEN 'white' THEN s.white_accuracy WHEN 'black' THEN s.black_accuracy END)";

pub(crate) fn where_of(query: &SearchQuery) -> Where {
    let mut binds = Vec::new();
    let mut parts = vec!["1 = 1".to_owned()];
    for (_, group) in query.groups() {
        let ors: Vec<String> = group.into_iter().map(|f| fragment(f, &mut binds)).collect();
        parts.push(format!("({})", ors.join(" OR ")));
    }
    Where {
        sql: parts.join(" AND "),
        binds,
        order: order_by(query.sort),
    }
}

/// The rating of the side the user played, and of the other side.
const MY_ELO: &str =
    "(CASE g.my_color WHEN 'white' THEN g.white_elo WHEN 'black' THEN g.black_elo END)";
const RIVAL_ELO: &str =
    "(CASE g.my_color WHEN 'white' THEN g.black_elo WHEN 'black' THEN g.white_elo END)";
/// The moves of a game: full moves, from the plies.
const MOVES: &str = "(((SELECT COUNT(*) FROM plies c WHERE c.game_id = g.id) + 1) / 2)";
/// The half-moves of a game, as `GameCardData::ply_count` holds them.
const PLIES: &str = "(SELECT COUNT(*) FROM plies c WHERE c.game_id = g.id)";

/// The `ORDER BY` list of a sort. Ties are always newest first; a game with no value for the sort
/// comes after every game that has one (the same rule as `Sort::compare`).
pub(crate) fn order_by(sort: Sort) -> String {
    let mine = |col: &str| {
        format!(
            "(CASE g.my_color WHEN 'white' THEN s.white_{col} WHEN 'black' THEN s.black_{col} END)"
        )
    };
    let last = |expr: &str, dir: &str| format!("({expr} IS NULL), {expr} {dir}, g.id DESC");
    match sort {
        Sort::Newest => "g.id DESC".to_owned(),
        Sort::Oldest => "g.id ASC".to_owned(),
        Sort::AccuracyLow => last(MY_ACCURACY, "ASC"),
        Sort::AccuracyHigh => last(MY_ACCURACY, "DESC"),
        Sort::MostMistakes => last(&mine("mistakes"), "DESC"),
        Sort::BiggestRatingGap => last(&format!("ABS({MY_ELO} - {RIVAL_ELO})"), "DESC"),
        Sort::Longest => format!("{PLIES} DESC, g.id DESC"),
        Sort::Shortest => format!("{PLIES} ASC, g.id DESC"),
    }
}

/// `%`, `_` and the escape character itself mean themselves in a search word.
fn like_escape(text: &str) -> String {
    text.replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_")
}

fn fragment(filter: &Filter, binds: &mut Vec<Bind>) -> String {
    match filter {
        Filter::Result(word) => match word {
            ResultWord::Won => "((g.my_color = 'white' AND g.result = '1-0') \
                 OR (g.my_color = 'black' AND g.result = '0-1'))"
                .to_owned(),
            ResultWord::Lost => "((g.my_color = 'white' AND g.result = '0-1') \
                 OR (g.my_color = 'black' AND g.result = '1-0'))"
                .to_owned(),
            ResultWord::Drawn => "g.result = '1/2-1/2'".to_owned(),
            ResultWord::WhiteWon => "g.result = '1-0'".to_owned(),
            ResultWord::BlackWon => "g.result = '0-1'".to_owned(),
        },
        Filter::Colour(c) => {
            binds.push(Bind::Text(
                match c {
                    Color::White => "white",
                    Color::Black => "black",
                }
                .to_owned(),
            ));
            "g.my_color = ?".to_owned()
        }
        Filter::Family(prefix) => {
            binds.push(Bind::Text(format!("{}%", like_escape(prefix))));
            "lower(g.opening_family) LIKE ? ESCAPE '!'".to_owned()
        }
        Filter::StartsWith(moves) => {
            // one test per move: the game's ply at that place is that move, check marks left out
            let tests: Vec<String> = moves
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    binds.push(Bind::Text(m.clone()));
                    format!(
                        "EXISTS (SELECT 1 FROM plies p WHERE p.game_id = g.id AND p.ply = {i} \
                         AND replace(replace(p.san, '+', ''), '#', '') = ?)"
                    )
                })
                .collect();
            if tests.is_empty() {
                "1 = 0".to_owned()
            } else {
                format!("({})", tests.join(" AND "))
            }
        }
        Filter::FamilyIs(name) => {
            binds.push(Bind::Text(name.clone()));
            "lower(g.opening_family) = ?".to_owned()
        }
        Filter::Speed(s) => {
            binds.push(Bind::Text(s.as_str().to_owned()));
            "g.speed = ?".to_owned()
        }
        Filter::Opponent(name) => {
            binds.push(Bind::Text(format!("%{}%", like_escape(name))));
            "lower(CASE g.my_color WHEN 'white' THEN g.black WHEN 'black' THEN g.white \
             ELSE g.white || ' ' || g.black END) LIKE ? ESCAPE '!'"
                .to_owned()
        }
        Filter::MovesUnder(n) => {
            binds.push(Bind::Int(i64::from(*n)));
            "(((SELECT COUNT(*) FROM plies c WHERE c.game_id = g.id) + 1) / 2) < ?".to_owned()
        }
        Filter::MovesOver(n) => {
            binds.push(Bind::Int(i64::from(*n)));
            "(((SELECT COUNT(*) FROM plies c WHERE c.game_id = g.id) + 1) / 2) > ?".to_owned()
        }
        Filter::AccuracyBetween(lo, hi) => {
            binds.extend([
                Bind::Real(*lo),
                Bind::Real(*hi),
                Bind::Real(*lo),
                Bind::Real(*hi),
                Bind::Real(*lo),
                Bind::Real(*hi),
            ]);
            format!(
                "(({MY_ACCURACY} >= ? AND {MY_ACCURACY} <= ?) OR (g.my_color IS NULL AND \
                 ((s.white_accuracy >= ? AND s.white_accuracy <= ?) \
                 OR (s.black_accuracy >= ? AND s.black_accuracy <= ?))))"
            )
        }
        Filter::MovesBetween(lo, hi) => {
            binds.extend([Bind::Int(i64::from(*lo)), Bind::Int(i64::from(*hi))]);
            format!("({MOVES} >= ? AND {MOVES} <= ?)")
        }
        Filter::MyRating { min, max } => rating(MY_ELO, *min, *max, binds),
        Filter::Rival { min, max } => rating(RIVAL_ELO, *min, *max, binds),
        Filter::Analysed(want) => {
            binds.push(Bind::Int(i64::from(coach_core::model::ANALYSIS_VERSION)));
            if *want {
                "g.analysis_version >= ?".to_owned()
            } else {
                "g.analysis_version < ?".to_owned()
            }
        }
        // a star belongs to the game's own user, and the query reads that user's games only
        Filter::Starred(want) => format!(
            "{} (SELECT 1 FROM starred_games st WHERE st.game_id = g.id)",
            if *want { "EXISTS" } else { "NOT EXISTS" }
        ),
        Filter::Has(kind) => {
            let mask = i64::from(kind.bit());
            binds.extend([Bind::Int(mask), Bind::Int(mask)]);
            "((((CASE g.my_color WHEN 'white' THEN s.white_has WHEN 'black' THEN s.black_has END) & ?) <> 0) \
             OR (g.my_color IS NULL AND ((s.white_has | s.black_has) & ?) <> 0))"
                .to_owned()
        }
        Filter::AccuracyBelow(v) => accuracy("<", *v, binds),
        Filter::AccuracyAbove(v) => accuracy(">", *v, binds),
        Filter::Ending(t) => {
            binds.push(Bind::Text(t.as_str().to_owned()));
            "g.termination = ?".to_owned()
        }
        Filter::Assist(level) => {
            binds.push(Bind::Text(level.as_str().to_owned()));
            "g.id IN (SELECT ea.game_id FROM engine_games ea WHERE ea.mode = ?)".to_owned()
        }
        Filter::Played { from, to, .. } => {
            binds.push(Bind::Int(*from));
            binds.push(Bind::Int(*to));
            "(g.played_at >= ? AND g.played_at < ?)".to_owned()
        }
    }
}

/// A rating inside `min` to `max` (ends included, either may be open). A game with no side or no
/// rating has NULL, and a comparison with NULL is never true.
fn rating(expr: &str, min: Option<u16>, max: Option<u16>, binds: &mut Vec<Bind>) -> String {
    let mut parts = Vec::new();
    if let Some(m) = min {
        binds.push(Bind::Int(i64::from(m)));
        parts.push(format!("{expr} >= ?"));
    }
    if let Some(m) = max {
        binds.push(Bind::Int(i64::from(m)));
        parts.push(format!("{expr} <= ?"));
    }
    if parts.is_empty() {
        return format!("{expr} IS NOT NULL");
    }
    format!("({})", parts.join(" AND "))
}

/// The user's side, or either side when the game has no side (a study game). A game with no
/// stats has NULL accuracy, and a comparison with NULL is never true.
fn accuracy(op: &str, value: f64, binds: &mut Vec<Bind>) -> String {
    binds.extend([Bind::Real(value), Bind::Real(value), Bind::Real(value)]);
    format!(
        "({MY_ACCURACY} {op} ? OR (g.my_color IS NULL AND \
         (s.white_accuracy {op} ? OR s.black_accuracy {op} ?)))"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::details::Speed;

    fn query(filters: Vec<Filter>) -> SearchQuery {
        SearchQuery {
            view: coach_core::details::Origin::Own,
            filters,
            unknown: Vec::new(),
            sort: Sort::Newest,
            understood_words: 0,
        }
    }

    #[test]
    fn an_empty_search_filters_nothing() {
        let w = where_of(&query(vec![]));
        assert_eq!(w.sql, "1 = 1");
        assert!(w.binds.is_empty());
    }

    #[test]
    fn values_are_bound_never_pasted() {
        let w = where_of(&query(vec![Filter::Opponent(
            "o'brien'; drop table games;--".into(),
        )]));
        assert!(!w.sql.contains("drop"), "{}", w.sql);
        assert_eq!(w.sql.matches('?').count(), w.binds.len());
    }

    #[test]
    fn same_kind_is_or_and_different_kinds_are_and() {
        let w = where_of(&query(vec![
            Filter::Speed(Speed::Blitz),
            Filter::Speed(Speed::Rapid),
            Filter::Colour(Color::Black),
        ]));
        assert_eq!(
            w.sql,
            "1 = 1 AND (g.speed = ? OR g.speed = ?) AND (g.my_color = ?)"
        );
    }

    #[test]
    fn wildcards_in_a_word_mean_themselves() {
        assert_eq!(like_escape("50%_off!"), "50!%!_off!!");
    }

    #[test]
    fn s10ab_new_filters_bind_every_value_and_never_paste_one() {
        use coach_core::details::Termination;
        let _ = Termination::Time;
        for filter in [
            Filter::AccuracyBetween(20.0, 60.0),
            Filter::MovesBetween(20, 40),
            Filter::MyRating {
                min: Some(100),
                max: Some(300),
            },
            Filter::MyRating {
                min: None,
                max: Some(300),
            },
            Filter::MyRating {
                min: None,
                max: None,
            },
            Filter::Rival {
                min: Some(1),
                max: None,
            },
            Filter::Analysed(true),
            Filter::Analysed(false),
            Filter::Starred(true),
            Filter::Starred(false),
            Filter::Has(coach_core::search::HasKind::MissedMate),
        ] {
            let w = where_of(&query(vec![filter.clone()]));
            assert_eq!(
                w.sql.matches('?').count(),
                w.binds.len(),
                "{filter:?}: {}",
                w.sql
            );
        }
    }

    #[test]
    fn s10ab_every_sort_has_an_order_that_ends_newest_first() {
        for sort in Sort::ALL {
            let order = order_by(sort);
            assert!(order.contains("g.id"), "{sort:?}: {order}");
            if !matches!(sort, Sort::Oldest) {
                assert!(order.ends_with("g.id DESC"), "{sort:?}: {order}");
            }
        }
        assert_eq!(order_by(Sort::Oldest), "g.id ASC");
    }
}
