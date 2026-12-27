//! Lichess puzzles for practice (Step 10aq): the shipped set, its themes and bands, the rule that
//! moves him up or down a band, and how an answer is judged. Pure: the set is bytes inside the
//! program, and nothing here reads a file or asks an engine (the check of the set does, in
//! `coach puzzle-set --check`, through `first_move_holds`).
//!
//! These puzzles are practice only: no review, no schedule, and nothing here is read by the
//! Dashboard, the streak or the hub's own sections. They are kept apart on purpose, the way study
//! games are (10w).
//!
//! Source: the Lichess puzzle database, which Lichess releases into the public domain (CC0).

use crate::model::{EngineLine, Eval, Fen};
use crate::winchance::win_chance;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The five themes of practice: the 10o themes that Lichess also tags. `Mate` is mate in 1 to 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OutsideTheme {
    Fork,
    Pin,
    HangingPiece,
    BackRankMate,
    Mate,
}

/// The five, in the order the hub lists them.
pub const THEMES: [OutsideTheme; 5] = [
    OutsideTheme::Fork,
    OutsideTheme::Pin,
    OutsideTheme::HangingPiece,
    OutsideTheme::BackRankMate,
    OutsideTheme::Mate,
];

impl OutsideTheme {
    /// The key stored and sent to the screen.
    pub fn key(self) -> &'static str {
        match self {
            OutsideTheme::Fork => "fork",
            OutsideTheme::Pin => "pin",
            OutsideTheme::HangingPiece => "hanging_piece",
            OutsideTheme::BackRankMate => "back_rank_mate",
            OutsideTheme::Mate => "mate",
        }
    }

    /// The words the app shows.
    pub fn label(self) -> &'static str {
        match self {
            OutsideTheme::Fork => "Fork",
            OutsideTheme::Pin => "Pin",
            OutsideTheme::HangingPiece => "Hanging piece",
            OutsideTheme::BackRankMate => "Back-rank mate",
            OutsideTheme::Mate => "Mate in 1 to 3",
        }
    }

    pub fn from_key(key: &str) -> Option<OutsideTheme> {
        THEMES.into_iter().find(|t| t.key() == key)
    }

    /// The theme of one Lichess tag; `None` for every tag the set does not use.
    pub fn from_lichess(tag: &str) -> Option<OutsideTheme> {
        match tag {
            "fork" => Some(OutsideTheme::Fork),
            "pin" => Some(OutsideTheme::Pin),
            "hangingPiece" => Some(OutsideTheme::HangingPiece),
            "backRankMate" => Some(OutsideTheme::BackRankMate),
            "mateIn1" | "mateIn2" | "mateIn3" => Some(OutsideTheme::Mate),
            _ => None,
        }
    }

    /// The theme of one of his own puzzles, from its 10o theme bits and whether the 10an reason of
    /// the move was a missed mate. The first match in the order back-rank mate, fork, pin,
    /// hanging piece, mate in 1 to 3; mate in 4 or more has no set (Lichess's mate puzzles here
    /// stop at 3); a missed-mate reason with no theme gives `Mate`; nothing gives `None`, so no
    /// button is shown rather than a guess.
    pub fn of_own(theme_bits: u8, missed_mate_reason: bool) -> Option<OutsideTheme> {
        use crate::themes::{
            BACK_RANK_MATE, FORK, HANGING_PIECE, MATE_IN_1, MATE_IN_2, MATE_IN_3, PIN,
        };
        let has = |bit: u8| theme_bits & bit != 0;
        if has(BACK_RANK_MATE) {
            Some(OutsideTheme::BackRankMate)
        } else if has(FORK) {
            Some(OutsideTheme::Fork)
        } else if has(PIN) {
            Some(OutsideTheme::Pin)
        } else if has(HANGING_PIECE) {
            Some(OutsideTheme::HangingPiece)
        } else if has(MATE_IN_1 | MATE_IN_2 | MATE_IN_3) || missed_mate_reason {
            Some(OutsideTheme::Mate)
        } else {
            None
        }
    }
}

/// A difficulty band of the set, easiest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Band {
    Easy,
    Middle,
    Harder,
}

pub const BANDS: [Band; 3] = [Band::Easy, Band::Middle, Band::Harder];

impl Band {
    /// 0, 1, 2: what is stored.
    pub fn index(self) -> u8 {
        match self {
            Band::Easy => 0,
            Band::Middle => 1,
            Band::Harder => 2,
        }
    }

    pub fn from_index(index: u8) -> Option<Band> {
        BANDS.into_iter().find(|b| b.index() == index)
    }

    /// The Lichess ratings the band holds, both ends included.
    pub fn range(self) -> (u32, u32) {
        match self {
            Band::Easy => (399, 799),
            Band::Middle => (800, 1199),
            Band::Harder => (1200, 1599),
        }
    }

    pub fn label(self) -> String {
        let (low, high) = self.range();
        format!("{low}-{high}")
    }

    /// The band of a rating; `None` outside 399 to 1599.
    pub fn of_rating(rating: u32) -> Option<Band> {
        BANDS.into_iter().find(|b| {
            let (low, high) = b.range();
            (low..=high).contains(&rating)
        })
    }

    pub fn up(self) -> Band {
        match self {
            Band::Easy => Band::Middle,
            Band::Middle | Band::Harder => Band::Harder,
        }
    }

    pub fn down(self) -> Band {
        match self {
            Band::Easy | Band::Middle => Band::Easy,
            Band::Harder => Band::Middle,
        }
    }
}

/// A puzzle of the shipped set. `fen` is the position before the opponent's first move, as in the
/// Lichess file: `moves[0]` is the opponent's, `moves[1]` the first of his, then the replies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsidePuzzle {
    pub id: String,
    pub fen: Fen,
    pub moves: Vec<String>,
    pub rating: u32,
    pub themes: Vec<OutsideTheme>,
    /// The Lichess tags the row was picked with (`fork`, `mateIn2`, ...).
    pub tags: Vec<String>,
}

impl OutsidePuzzle {
    /// The length of the mate the puzzle promises (`mateIn1` to `mateIn3`).
    pub fn mate_in(&self) -> Option<u32> {
        mate_length(&self.tags)
    }

    /// The position he sees: after the opponent's first move.
    pub fn start(&self) -> Option<Fen> {
        self.fen.after_uci(self.moves.first()?)
    }

    /// The solution from his first move on: his move, the reply, his move, and so on.
    pub fn solution(&self) -> &[String] {
        self.moves.get(1..).unwrap_or(&[])
    }

    /// How many moves he plays: the solution's moves at even places.
    pub fn solver_moves(&self) -> usize {
        self.solution().len().div_ceil(2)
    }

    pub fn band(&self) -> Option<Band> {
        Band::of_rating(self.rating)
    }

    /// The position he faces at `step` (0 is the start), after his earlier moves and the replies.
    pub fn fen_at(&self, step: usize) -> Option<Fen> {
        let mut fen = self.start()?;
        for uci in self.solution().iter().take(step * 2) {
            fen = fen.after_uci(uci)?;
        }
        Some(fen)
    }
}

/// True when `uci` checkmates in `fen`.
fn mates(fen: &Fen, uci: &str) -> bool {
    fen.after_uci(uci)
        .is_some_and(|after| after.in_check() && after.legal_ucis().is_empty())
}

/// What one move of his did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judgement {
    /// Right; `reply` is the app's answer when the puzzle goes on, `None` when it is over.
    Right {
        reply: Option<String>,
    },
    Wrong,
}

/// Judges his move at `step` by the listed solution. At the last move any move that gives
/// checkmate is right too (a mate in 1 has more than one). `None` when the step is past the end or
/// the move is not legal where he stands.
pub fn judge_move(puzzle: &OutsidePuzzle, step: usize, uci: &str) -> Option<Judgement> {
    let uci = uci.trim().to_ascii_lowercase();
    let here = puzzle.fen_at(step)?;
    here.after_uci(&uci)?;
    let solution = puzzle.solution();
    let expected = solution.get(step * 2)?;
    let last = step * 2 + 1 >= solution.len();
    if &uci == expected || (last && mates(&here, &uci)) {
        let reply = solution.get(step * 2 + 1).cloned();
        return Some(Judgement::Right { reply });
    }
    Some(Judgement::Wrong)
}

/// Three wrong answers end a practice puzzle as failed.
pub const MISSES_ALLOWED: u32 = 3;
/// A band moves up after this many solved...
pub const UP_SOLVED: usize = 8;
/// ...of the last this many in it, and down after this many failed.
pub const WINDOW: usize = 10;
pub const DOWN_FAILED: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandMove {
    Stay,
    Up,
    Down,
}

/// Whether a run of results in one band (oldest first, true = solved) moves him. Only the last
/// `WINDOW` count. Up needs a full window with `UP_SOLVED` solved; down needs `DOWN_FAILED`
/// failed. The caller restarts the window when the band changes.
pub fn band_move(results: &[bool]) -> BandMove {
    let recent = &results[results.len().saturating_sub(WINDOW)..];
    let solved = recent.iter().filter(|s| **s).count();
    let failed = recent.len() - solved;
    if recent.len() == WINDOW && solved >= UP_SOLVED {
        BandMove::Up
    } else if failed >= DOWN_FAILED {
        BandMove::Down
    } else {
        BandMove::Stay
    }
}

/// One answer, as kept: which puzzle, in which theme and band, on which day, and whether he solved
/// it (no third wrong answer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Order of saving; 0 before it is saved.
    pub seq: i64,
    pub puzzle: String,
    pub theme: OutsideTheme,
    pub band: Band,
    pub day: time::Date,
    pub solved: bool,
}

/// Where he is in one theme: his band, and the answer after which the window of that band began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub band: Band,
    pub since: i64,
}

impl Level {
    /// A theme starts in the easiest band with every answer in the window.
    pub const START: Level = Level {
        band: Band::Easy,
        since: 0,
    };
}

/// His level in a theme after `answers` (all of his answers in that theme, oldest first, the last
/// one just saved): the band moves when the window rule says so, and the new window starts after
/// this answer.
pub fn level_after(level: Level, answers: &[Answer]) -> Level {
    let results: Vec<bool> = answers
        .iter()
        .filter(|a| a.band == level.band && a.seq > level.since)
        .map(|a| a.solved)
        .collect();
    let since = answers.last().map_or(level.since, |a| a.seq);
    match band_move(&results) {
        BandMove::Stay => level,
        BandMove::Up => Level {
            band: level.band.up(),
            since,
        },
        BandMove::Down => Level {
            band: level.band.down(),
            since,
        },
    }
}

/// How many puzzles of a theme he solved in each band, and how many the band holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BandCount {
    pub solved: usize,
    pub total: usize,
}

/// The next puzzle of a theme in a band: first one he has not answered yet, in the set's order;
/// then one he failed (the one failed longest ago, so a failed puzzle never comes straight back);
/// then, when every puzzle is solved, the one answered longest ago. `answers` is oldest first.
pub fn next_in<'a>(
    set: &'a [OutsidePuzzle],
    theme: OutsideTheme,
    band: Band,
    answers: &[Answer],
) -> Option<&'a OutsidePuzzle> {
    let mine = |p: &&OutsidePuzzle| p.themes.contains(&theme) && p.band() == Some(band);
    let last = |id: &str| answers.iter().rposition(|a| a.puzzle == id);
    let solved = |id: &str| answers.iter().any(|a| a.puzzle == id && a.solved);
    if let Some(p) = set.iter().filter(mine).find(|p| last(&p.id).is_none()) {
        return Some(p);
    }
    // not solved yet (failed), then solved; inside each, the one answered longest ago
    set.iter()
        .filter(mine)
        .min_by_key(|p| (solved(&p.id), last(&p.id)))
}

/// Counts per band for one theme.
pub fn counts(set: &[OutsidePuzzle], theme: OutsideTheme, answers: &[Answer]) -> [BandCount; 3] {
    let mut out = [BandCount::default(); 3];
    for p in set.iter().filter(|p| p.themes.contains(&theme)) {
        let Some(band) = p.band() else { continue };
        let slot = &mut out[usize::from(band.index())];
        slot.total += 1;
        if answers.iter().any(|a| a.puzzle == p.id && a.solved) {
            slot.solved += 1;
        }
    }
    out
}

/// The set's header line.
pub const HEADER: &str = "id\tfen\tmoves\trating\tthemes";

/// The rows of a set file, and how many lines were skipped as malformed.
#[derive(Debug, Default)]
pub struct Parsed {
    pub puzzles: Vec<OutsidePuzzle>,
    pub skipped: usize,
}

/// Reads the text of a set: `id`, `fen`, `moves`, `rating`, `themes` separated by tabs (moves and
/// themes by spaces). A line that does not fit is skipped and counted, never guessed at.
pub fn parse_set(text: &str) -> Parsed {
    let mut out = Parsed::default();
    for line in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        match parse_row(line) {
            Some(p) => out.puzzles.push(p),
            None => out.skipped += 1,
        }
    }
    out
}

fn parse_row(line: &str) -> Option<OutsidePuzzle> {
    let f: Vec<&str> = line.split('\t').collect();
    let [id, fen, moves, rating, themes] = f.as_slice() else {
        return None;
    };
    let moves: Vec<String> = moves.split_whitespace().map(str::to_owned).collect();
    let tags: Vec<String> = themes.split_whitespace().map(str::to_owned).collect();
    // the goal tags say what the line wins, not what it shows; every other tag must be a theme
    let themes: Vec<OutsideTheme> = tags
        .iter()
        .filter(|t| !crate::goal::GOAL_TAGS.contains(&t.as_str()))
        .map(|t| OutsideTheme::from_lichess(t))
        .collect::<Option<Vec<_>>>()?;
    let fen = Fen((*fen).to_owned());
    let well_formed = !id.is_empty()
        && moves.len() >= 2
        && moves.iter().all(|m| (4..=5).contains(&m.len()))
        && !themes.is_empty()
        && fen.0.split_whitespace().count() >= 4;
    if !well_formed {
        return None;
    }
    Some(OutsidePuzzle {
        id: (*id).to_owned(),
        fen,
        moves,
        rating: rating.parse().ok()?,
        themes,
        tags,
    })
}

/// The text of a set from the rows, header first; the inverse of `parse_set`. A theme is written as
/// the Lichess tag the row was picked with.
pub fn write_set(rows: &[OutsidePuzzle]) -> String {
    let mut out = format!("{HEADER}\n");
    for p in rows {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            p.id,
            p.fen.0,
            p.moves.join(" "),
            p.rating,
            p.tags.join(" ")
        ));
    }
    out
}

/// The set that ships with the program.
const EMBEDDED: &str = include_str!("../data/lichess-puzzles.tsv");

/// The shipped set, read once.
pub fn embedded() -> &'static Parsed {
    static SET: OnceLock<Parsed> = OnceLock::new();
    SET.get_or_init(|| parse_set(EMBEDDED))
}

/// Points of win chance a first move may give up against the engine's best and still pass.
pub const FIRST_MOVE_MARGIN: f64 = 3.0;

/// The engine check of one puzzle's first solver move. `lines` are the engine's two best lines
/// (MultiPV 2) in the position he faces, `mate_in` the length of the mate when the puzzle is a
/// mate. The move holds when it is the engine's best, or within `FIRST_MOVE_MARGIN` points of it;
/// a mate must stay a mate of the same length or faster. A move that mates at once always holds.
pub fn first_move_holds(
    fen: &Fen,
    first: &str,
    mate_in: Option<u32>,
    lines: &[EngineLine],
) -> bool {
    if mates(fen, first) {
        return true;
    }
    let Some(mine) = lines
        .iter()
        .find(|l| l.pv.first().map(String::as_str) == Some(first))
    else {
        return false;
    };
    if let Some(n) = mate_in {
        return matches!(mine.eval, Eval::Mate(m) if m > 0 && m as u32 <= n);
    }
    lines
        .first()
        .is_some_and(|top| win_chance(top.eval) - win_chance(mine.eval) <= FIRST_MOVE_MARGIN)
}

/// Searches the position he faces in `puzzle` (MultiPV 2 at `depth`) and says whether its first
/// move holds (`first_move_holds`). The engine runs here only in `coach puzzle-set --check`; the
/// test replays the recorded answers.
pub async fn check_puzzle<E: crate::ports::Engine>(
    engine: &E,
    puzzle: &OutsidePuzzle,
    depth: u8,
) -> Result<bool, crate::error::EngineError> {
    let (Some(start), Some(first)) = (puzzle.start(), puzzle.solution().first()) else {
        return Ok(false);
    };
    let analysis = engine
        .analyse(
            &start,
            crate::model::Limits {
                depth,
                multipv: 2,
                strength: crate::model::Strength::Full,
                nodes: None,
            },
        )
        .await?;
    Ok(first_move_holds(
        &start,
        first,
        puzzle.mate_in(),
        &analysis.lines,
    ))
}

/// The mate length a puzzle promises: from its Lichess tags (`mateIn1` to `mateIn3`).
pub fn mate_length(tags: &[String]) -> Option<u32> {
    tags.iter().find_map(|t| match t.as_str() {
        "mateIn1" => Some(1),
        "mateIn2" => Some(2),
        "mateIn3" => Some(3),
        _ => None,
    })
}

/// Every puzzle by id.
pub fn by_id(set: &[OutsidePuzzle]) -> HashMap<&str, &OutsidePuzzle> {
    set.iter().map(|p| (p.id.as_str(), p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puzzle(id: &str, rating: u32, themes: &[OutsideTheme]) -> OutsidePuzzle {
        // 1. e4 e5 2. Qh5 Nc6 3. Bc4 Nf6?? 4. Qxf7# (Lichess form: the opponent's Nf6 comes first)
        OutsidePuzzle {
            id: id.to_owned(),
            fen: Fen(
                "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3".to_owned(),
            ),
            moves: ["g8f6", "h5f7"].map(str::to_owned).to_vec(),
            rating,
            themes: themes.to_vec(),
            tags: vec!["mateIn1".to_owned()],
        }
    }

    fn answer(seq: i64, theme: OutsideTheme, band: Band, solved: bool) -> Answer {
        Answer {
            seq,
            puzzle: format!("p{seq}"),
            theme,
            band,
            day: time::Date::MIN,
            solved,
        }
    }

    #[test]
    fn s10aq_3_each_theme_of_his_own_maps_to_one_practice_theme() {
        use crate::themes::*;
        let of = |bits, reason| OutsideTheme::of_own(bits, reason);
        assert_eq!(of(FORK, false), Some(OutsideTheme::Fork));
        assert_eq!(of(PIN, false), Some(OutsideTheme::Pin));
        assert_eq!(of(HANGING_PIECE, false), Some(OutsideTheme::HangingPiece));
        assert_eq!(of(BACK_RANK_MATE, false), Some(OutsideTheme::BackRankMate));
        for bit in [MATE_IN_1, MATE_IN_2, MATE_IN_3] {
            assert_eq!(of(bit, false), Some(OutsideTheme::Mate));
        }
        // a mate in 4 or more has no Lichess set here: no button, no guess
        assert_eq!(of(MATE_IN_4_OR_MORE, false), None);
        // a missed-mate reason with no theme still gives mate
        assert_eq!(of(0, true), Some(OutsideTheme::Mate));
        // nothing: nothing
        assert_eq!(of(0, false), None);
        // several: the most specific first (a back-rank mate is also a mate in 1)
        assert_eq!(
            of(BACK_RANK_MATE | MATE_IN_1, false),
            Some(OutsideTheme::BackRankMate)
        );
        assert_eq!(of(FORK | PIN, false), Some(OutsideTheme::Fork));
    }

    #[test]
    fn s10aq_3_a_lichess_tag_maps_only_when_the_set_uses_it() {
        for (tag, theme) in [
            ("fork", OutsideTheme::Fork),
            ("pin", OutsideTheme::Pin),
            ("hangingPiece", OutsideTheme::HangingPiece),
            ("backRankMate", OutsideTheme::BackRankMate),
            ("mateIn1", OutsideTheme::Mate),
            ("mateIn2", OutsideTheme::Mate),
            ("mateIn3", OutsideTheme::Mate),
        ] {
            assert_eq!(OutsideTheme::from_lichess(tag), Some(theme));
        }
        assert_eq!(OutsideTheme::from_lichess("mateIn4"), None);
        assert_eq!(OutsideTheme::from_lichess("skewer"), None);
        for t in THEMES {
            assert_eq!(OutsideTheme::from_key(t.key()), Some(t));
        }
    }

    #[test]
    fn s10aq_4_the_band_edges() {
        let of = Band::of_rating;
        assert_eq!(of(398), None);
        assert_eq!(of(399), Some(Band::Easy));
        assert_eq!(of(799), Some(Band::Easy));
        assert_eq!(of(800), Some(Band::Middle));
        assert_eq!(of(1199), Some(Band::Middle));
        assert_eq!(of(1200), Some(Band::Harder));
        assert_eq!(of(1599), Some(Band::Harder));
        assert_eq!(of(1600), None);
        assert_eq!(Band::Easy.label(), "399-799");
        assert_eq!(Band::up(Band::Harder), Band::Harder);
        assert_eq!(Band::down(Band::Easy), Band::Easy);
        for b in BANDS {
            assert_eq!(Band::from_index(b.index()), Some(b));
        }
    }

    #[test]
    fn s10aq_5_a_band_moves_after_eight_of_ten_and_six_failed() {
        let run = |solved: usize, failed: usize| {
            let mut v = vec![true; solved];
            v.extend(vec![false; failed]);
            v
        };
        // 7 of 10 stays, 8 of 10 goes up, 10 of 10 goes up
        assert_eq!(band_move(&run(7, 3)), BandMove::Stay);
        assert_eq!(band_move(&run(8, 2)), BandMove::Up);
        assert_eq!(band_move(&run(10, 0)), BandMove::Up);
        // 8 solved of 8 is not yet "of the last 10"
        assert_eq!(band_move(&run(8, 0)), BandMove::Stay);
        // 5 failed stays, 6 failed goes down, even before ten answers
        assert_eq!(band_move(&run(5, 5)), BandMove::Stay);
        assert_eq!(band_move(&run(4, 6)), BandMove::Down);
        assert_eq!(band_move(&run(0, 6)), BandMove::Down);
        assert_eq!(band_move(&run(0, 5)), BandMove::Stay);
        // only the last ten count: a bad start is forgotten
        let mut long = vec![false; 5];
        long.extend(vec![true; 10]);
        assert_eq!(band_move(&long), BandMove::Up);
        assert_eq!(band_move(&[]), BandMove::Stay);
    }

    #[test]
    fn s10aq_5_the_window_restarts_at_a_band_move() {
        let theme = OutsideTheme::Fork;
        let mut answers: Vec<Answer> = (1..=8)
            .map(|i| answer(i, theme, Band::Easy, true))
            .collect();
        answers.extend((9..=10).map(|i| answer(i, theme, Band::Easy, false)));
        let up = level_after(Level::START, &answers);
        assert_eq!(
            up,
            Level {
                band: Band::Middle,
                since: 10
            }
        );
        // the same ten answers do not move him again in the new band
        assert_eq!(level_after(up, &answers), up);
        // six failures in the new band move him back down, counting only answers after the move
        let mut more = answers.clone();
        more.extend((11..=16).map(|i| answer(i, theme, Band::Middle, false)));
        assert_eq!(
            level_after(up, &more),
            Level {
                band: Band::Easy,
                since: 16
            }
        );
        // answers of another band never count
        let other = vec![answer(1, theme, Band::Harder, false); 8];
        assert_eq!(level_after(Level::START, &other), Level::START);
        // the top and bottom bands stay where they are
        let top = Level {
            band: Band::Harder,
            since: 0,
        };
        let wins: Vec<Answer> = (1..=10)
            .map(|i| answer(i, theme, Band::Harder, true))
            .collect();
        assert_eq!(level_after(top, &wins).band, Band::Harder);
        let bottom: Vec<Answer> = (1..=6)
            .map(|i| answer(i, theme, Band::Easy, false))
            .collect();
        assert_eq!(level_after(Level::START, &bottom).band, Band::Easy);
    }

    #[test]
    fn s10aq_2_a_set_is_read_and_a_malformed_row_is_skipped_and_counted() {
        let p = puzzle("abc12", 650, &[OutsideTheme::Mate]);
        let good = write_set(std::slice::from_ref(&p));
        let text = format!(
            "{good}broken line\nonly\ttwo\nx1\tfen with four fields here\te2e4\t700\tskewer\n\nx2\tfen with four fields here\te2e4 e7e5\tnot a number\tfork\n"
        );
        let parsed = parse_set(&text);
        assert_eq!(parsed.puzzles, vec![p]);
        // the broken line, the short row, an unknown tag, a rating that is not a number: 4
        assert_eq!(parsed.skipped, 4);
        assert_eq!(parse_set("").puzzles.len(), 0);
    }

    #[test]
    fn s10aq_2_the_shipped_set_unpacks_and_has_all_themes_and_bands() {
        let set = embedded();
        assert_eq!(set.skipped, 0, "no row of the shipped set is malformed");
        for theme in THEMES {
            let c = counts(&set.puzzles, theme, &[]);
            for (band, count) in BANDS.iter().zip(c) {
                assert!(
                    count.total > 0,
                    "{} has no puzzle in {}",
                    theme.key(),
                    band.label()
                );
            }
        }
    }

    #[test]
    fn s10aq_7_the_solution_is_the_answer_and_any_mate_counts_on_the_last_move() {
        let p = puzzle("abc12", 650, &[OutsideTheme::Mate]);
        // he faces the position after Nf6; Qxf7 is the solution and mates
        let right = judge_move(&p, 0, "h5f7");
        assert_eq!(right, Some(Judgement::Right { reply: None }));
        assert_eq!(judge_move(&p, 0, " H5F7 "), right);
        // a legal move that is not the solution is wrong
        assert_eq!(judge_move(&p, 0, "h5h4"), Some(Judgement::Wrong));
        // an illegal move or a step past the end is not judged at all
        assert_eq!(judge_move(&p, 0, "h5h8"), None);
        assert_eq!(judge_move(&p, 1, "h5f7"), None);
        assert_eq!(p.solver_moves(), 1);
        // the last move accepts another mate: Rd8# is listed, Re8# mates too, g3 does not
        let alt = OutsidePuzzle {
            fen: Fen("6k1/5ppp/8/8/8/8/5PPP/3RR1K1 b - - 0 1".to_owned()),
            moves: ["g8h8", "d1d8"].map(str::to_owned).to_vec(),
            ..p.clone()
        };
        assert_eq!(
            judge_move(&alt, 0, "d1d8"),
            Some(Judgement::Right { reply: None })
        );
        assert_eq!(
            judge_move(&alt, 0, "e1e8"),
            Some(Judgement::Right { reply: None })
        );
        assert_eq!(judge_move(&alt, 0, "g2g3"), Some(Judgement::Wrong));
    }

    #[test]
    fn s10aq_7_a_puzzle_that_goes_on_answers_with_the_reply() {
        // White (the opponent) plays e4; he plays ...e5, the app replies Nf3, he plays ...Nc6
        let p = OutsidePuzzle {
            fen: Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned()),
            moves: ["e2e4", "e7e5", "g1f3", "b8c6"].map(str::to_owned).to_vec(),
            ..puzzle("two", 900, &[OutsideTheme::Fork])
        };
        assert_eq!(p.solver_moves(), 2);
        let first = judge_move(&p, 0, "e7e5");
        assert_eq!(
            first,
            Some(Judgement::Right {
                reply: Some("g1f3".to_owned())
            })
        );
        // the second move faces the position after the reply
        assert_eq!(
            p.fen_at(1).map(|f| f.position_key()),
            Some("rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq -".to_owned())
        );
        assert_eq!(
            judge_move(&p, 1, "b8c6"),
            Some(Judgement::Right { reply: None })
        );
        assert_eq!(judge_move(&p, 1, "a7a6"), Some(Judgement::Wrong));
    }

    #[test]
    fn s10aq_2_a_failed_puzzle_does_not_come_straight_back() {
        let theme = OutsideTheme::Fork;
        let set = vec![
            puzzle("a", 500, &[theme]),
            puzzle("b", 600, &[theme]),
            puzzle("c", 700, &[theme]),
        ];
        let id = |p: Option<&OutsidePuzzle>| p.map(|p| p.id.clone());
        let answered = |puzzle: &str, seq, solved| Answer {
            puzzle: puzzle.to_owned(),
            ..answer(seq, theme, Band::Easy, solved)
        };
        // a was failed: the next one is a puzzle he has not seen
        let after_fail = [answered("a", 1, false)];
        assert_eq!(
            id(next_in(&set, theme, Band::Easy, &after_fail)),
            Some("b".into())
        );
        // every puzzle seen once, a failed and the others solved: the failed one comes back first
        let all = [
            answered("a", 1, false),
            answered("b", 2, true),
            answered("c", 3, true),
        ];
        assert_eq!(id(next_in(&set, theme, Band::Easy, &all)), Some("a".into()));
        // two failed: the one failed longest ago
        let two = [
            answered("b", 1, false),
            answered("a", 2, false),
            answered("c", 3, true),
        ];
        assert_eq!(id(next_in(&set, theme, Band::Easy, &two)), Some("b".into()));
    }

    #[test]
    fn s10aq_2_the_next_puzzle_is_the_first_unsolved_then_the_oldest_answered() {
        let theme = OutsideTheme::Fork;
        let set = vec![
            puzzle("a", 500, &[theme]),
            puzzle("b", 600, &[theme]),
            puzzle("c", 700, &[OutsideTheme::Pin]),
            puzzle("d", 900, &[theme]),
        ];
        let id = |p: Option<&OutsidePuzzle>| p.map(|p| p.id.clone());
        let solved = |puzzle: &str, seq| Answer {
            puzzle: puzzle.to_owned(),
            ..answer(seq, theme, Band::Easy, true)
        };
        assert_eq!(id(next_in(&set, theme, Band::Easy, &[])), Some("a".into()));
        assert_eq!(
            id(next_in(&set, theme, Band::Easy, &[solved("a", 1)])),
            Some("b".into())
        );
        // every puzzle of the band solved: the one answered longest ago
        let all = [solved("b", 1), solved("a", 2)];
        assert_eq!(id(next_in(&set, theme, Band::Easy, &all)), Some("b".into()));
        // another band holds its own
        assert_eq!(
            id(next_in(&set, theme, Band::Middle, &[])),
            Some("d".into())
        );
        assert_eq!(next_in(&set, theme, Band::Harder, &[]), None);
        let c = counts(&set, theme, &[solved("a", 1)]);
        assert_eq!((c[0].solved, c[0].total), (1, 2));
        assert_eq!((c[1].solved, c[1].total), (0, 1));
    }

    #[test]
    fn s10aq_6_the_first_move_check_takes_the_best_move_or_one_within_three_points() {
        let fen =
            Fen("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4".to_owned());
        let line = |cp, mv: &str| EngineLine {
            eval: Eval::Cp(cp),
            pv: vec![mv.to_owned()],
        };
        let lines = [line(300, "h5f7"), line(290, "c4f7")];
        assert!(first_move_holds(&fen, "h5f7", None, &lines));
        // ten centipawns down is about one point of win chance: within the margin
        assert!(first_move_holds(&fen, "c4f7", None, &lines));
        // a move 300 centipawns worse is far outside it
        let far = [line(300, "h5f7"), line(0, "c4f7")];
        assert!(!first_move_holds(&fen, "c4f7", None, &far));
        // not among the two lines: no
        assert!(!first_move_holds(&fen, "e1e2", None, &lines));
        // a mate must stay a mate of the same length or faster
        let mates_in_2 = [
            EngineLine {
                eval: Eval::Mate(2),
                pv: vec!["h5f7".into()],
            },
            EngineLine {
                eval: Eval::Mate(3),
                pv: vec!["c4f7".into()],
            },
        ];
        assert!(first_move_holds(&fen, "h5f7", Some(2), &mates_in_2));
        assert!(!first_move_holds(&fen, "c4f7", Some(2), &mates_in_2));
        // a move that gives checkmate at once always holds
        let mated = Fen("6k1/5ppp/8/8/8/8/5PPP/3Q2K1 w - - 0 1".to_owned());
        assert!(first_move_holds(&mated, "d1d8", Some(1), &[]));
        assert_eq!(mate_length(&["fork".into(), "mateIn3".into()]), Some(3));
        assert_eq!(mate_length(&["fork".into()]), None);
    }

    /// Mutants (Batch 6 checkpoint): the words on the screen, the mate length, the lookup by id.
    #[test]
    fn s10aq_mut_labels_mate_lengths_and_the_lookup_by_id() {
        let labels: Vec<&str> = THEMES.into_iter().map(OutsideTheme::label).collect();
        assert_eq!(
            labels,
            [
                "Fork",
                "Pin",
                "Hanging piece",
                "Back-rank mate",
                "Mate in 1 to 3"
            ]
        );
        let p = puzzle("abc12", 650, &[OutsideTheme::Mate]);
        assert_eq!(p.mate_in(), Some(1));
        for (tag, n) in [("mateIn1", 1), ("mateIn2", 2), ("mateIn3", 3)] {
            assert_eq!(mate_length(&[tag.to_owned()]), Some(n));
        }
        assert_eq!(
            mate_length(&["mateIn4".to_owned(), "fork".to_owned()]),
            None
        );
        let a = puzzle("a", 500, &[OutsideTheme::Fork]);
        let b = puzzle("b", 900, &[OutsideTheme::Pin]);
        let set = [a.clone(), b.clone()];
        let map = by_id(&set);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("b"), Some(&&set[1]));
    }

    /// Mutants (Batch 6 checkpoint): another mate is right only on the last move of the solution.
    #[test]
    fn s10aq_mut_another_mate_counts_only_at_the_last_move() {
        // after ...Kh8 White plays g3 and, after ...Kg8, Rd8#; Rd8 already mates at once: wrong early
        let p = OutsidePuzzle {
            fen: Fen("6k1/5ppp/8/8/8/8/5PPP/3RR1K1 b - - 0 1".to_owned()),
            moves: ["g8h8", "g2g3", "h8g8", "d1d8"].map(str::to_owned).to_vec(),
            ..puzzle("two", 900, &[OutsideTheme::Mate])
        };
        assert_eq!(
            judge_move(&p, 0, "g2g3"),
            Some(Judgement::Right {
                reply: Some("h8g8".to_owned())
            })
        );
        assert_eq!(judge_move(&p, 0, "d1d8"), Some(Judgement::Wrong));
        assert_eq!(
            judge_move(&p, 1, "d1d8"),
            Some(Judgement::Right { reply: None })
        );
        assert_eq!(
            judge_move(&p, 1, "e1e8"),
            Some(Judgement::Right { reply: None })
        );
    }

    /// Mutant (Batch 6 checkpoint): the answer that began the window is not in the window.
    #[test]
    fn s10aq_mut_the_answer_the_window_began_after_is_not_counted() {
        let level = Level {
            band: Band::Easy,
            since: 5,
        };
        // an answer at `since` (solved) and nine solved after it: nine are in the window, not ten
        let mut answers = vec![answer(5, OutsideTheme::Fork, Band::Easy, true)];
        answers.extend((6..=14).map(|n| answer(n, OutsideTheme::Fork, Band::Easy, true)));
        assert_eq!(
            level_after(level, &answers),
            level,
            "nine answers: he stays"
        );
        // ten after it do move him up
        answers.push(answer(15, OutsideTheme::Fork, Band::Easy, true));
        assert_eq!(
            level_after(level, &answers),
            Level {
                band: Band::Middle,
                since: 15
            }
        );
    }

    /// Mutant (Batch 6 checkpoint): the next puzzle is of the theme and the band asked for.
    #[test]
    fn s10aq_mut_the_next_puzzle_is_of_the_theme_and_the_band_asked_for() {
        let pin_easy = puzzle("pin-easy", 500, &[OutsideTheme::Pin]);
        let fork_middle = puzzle("fork-middle", 900, &[OutsideTheme::Fork]);
        let fork_easy = puzzle("fork-easy", 500, &[OutsideTheme::Fork]);
        let set = [pin_easy, fork_middle, fork_easy];
        let next = next_in(&set, OutsideTheme::Fork, Band::Easy, &[]).map(|p| p.id.as_str());
        assert_eq!(next, Some("fork-easy"));
    }

    /// Mutant (Batch 6 checkpoint): "solved" is about that puzzle's own answers, not anyone's.
    #[test]
    fn s10aq_mut_a_failed_puzzle_comes_before_a_solved_one_answered_earlier() {
        let a = puzzle("a", 500, &[OutsideTheme::Fork]);
        let b = puzzle("b", 500, &[OutsideTheme::Fork]);
        let set = [a, b];
        let on = |id: &str, seq: i64, solved: bool| Answer {
            puzzle: id.to_owned(),
            ..answer(seq, OutsideTheme::Fork, Band::Easy, solved)
        };
        // b was solved first, a failed after: a is the one to try again
        let answers = [on("b", 1, true), on("a", 2, false)];
        let next = next_in(&set, OutsideTheme::Fork, Band::Easy, &answers);
        assert_eq!(next.map(|p| p.id.as_str()), Some("a"));
    }

    /// Mutants (Batch 6 checkpoint): each clause of a well-formed row.
    #[test]
    fn s10aq_mut_every_clause_of_a_well_formed_row_is_checked() {
        let fen = "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3";
        let row = |id: &str, fen: &str, moves: &str, themes: &str| {
            format!("header\n{id}\t{fen}\t{moves}\t650\t{themes}\n")
        };
        assert_eq!(
            parse_set(&row("ok", fen, "g8f6 h5f7", "mateIn1")).skipped,
            0
        );
        for bad in [
            row("", fen, "g8f6 h5f7", "mateIn1"),
            row("a", fen, "g8f6", "mateIn1"),
            row("a", fen, "g8f6 h5", "mateIn1"),
            row("a", fen, "g8f6 h5f7q8", "mateIn1"),
            row("a", fen, "g8f6 h5f7", ""),
            row("a", "r1bqkbnr b KQkq", "g8f6 h5f7", "mateIn1"),
        ] {
            let parsed = parse_set(&bad);
            assert_eq!((parsed.puzzles.len(), parsed.skipped), (0, 1), "{bad:?}");
        }
    }
}
