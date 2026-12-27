//! Counts what players play in the openings (Step 10br), for the tool that makes
//! `data/openings-played.tsv`. [`Games`] is fed the lines of a PGN file (Lichess's public games, CC0)
//! one by one: it counts how often each opening comes up among players under 1000 and keeps the first
//! moves of every game. [`Games::follow`] then counts which moves follow any position, for them and
//! for players of every level, whatever order of moves led there. The tool reads the file; this only
//! counts, and no name of a player is ever looked at.

use crate::details::opening_family;
use crate::model::Fen;
use crate::openings_played::Who;
use shakmaty::san::San;
use shakmaty::uci::UciMove;
use shakmaty::zobrist::Zobrist64;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Position, Role, Square};
use std::collections::{BTreeMap, HashMap};

/// A game counts as "under 1000" when the two ratings average below this.
pub const LEVEL: u32 = crate::openings_played::UNDER as u32;
/// How many half-moves of a game are kept: the own line of every opening, and its lesson, end before.
const PLIES: usize = 28;

const PROMOTIONS: [Role; 4] = [Role::Knight, Role::Bishop, Role::Rook, Role::Queen];

/// A move in two bytes, as millions of them are kept: from, to and what a pawn becomes. No legal
/// move packs to 0.
fn pack(mv: &UciMove) -> u16 {
    let UciMove::Normal {
        from,
        to,
        promotion,
    } = mv
    else {
        return 0;
    };
    let becomes = promotion
        .and_then(|r| PROMOTIONS.iter().position(|p| *p == r))
        .map_or(0, |i| i + 1);
    u16::try_from((becomes << 12) | (usize::from(*from) << 6) | usize::from(*to)).unwrap_or(0)
}

fn unpack(packed: u16) -> Option<UciMove> {
    let square = |n: u16| Square::try_from(u32::from(n & 63)).ok();
    let becomes = usize::from(packed >> 12);
    (packed != 0).then_some(())?;
    Some(UciMove::Normal {
        from: square(packed >> 6)?,
        to: square(packed)?,
        promotion: becomes
            .checked_sub(1)
            .and_then(|i| PROMOTIONS.get(i).copied()),
    })
}

/// What players do at a position: whose games were counted, how many went on from there, and the
/// moves in UCI with their games, the most played first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answers {
    pub who: Who,
    pub games: u32,
    pub moves: Vec<(String, u32)>,
}

/// The header lines of the game being read that decide whether it counts.
#[derive(Debug, Default)]
struct Head {
    event: Vec<u8>,
    white: Option<u32>,
    black: Option<u32>,
    finished: bool,
}

impl Head {
    /// Rated, not bullet, finished, with both ratings: `Some(true)` for players under 1000.
    fn counts(&self) -> Option<bool> {
        let event = String::from_utf8_lossy(&self.event).to_lowercase();
        let kind = event.split("http").next().unwrap_or_default();
        if !event.contains("rated") || kind.contains("bullet") || !self.finished {
            return None;
        }
        Some(self.white? + self.black? < 2 * LEVEL)
    }
}

/// The games read so far. Feed it with [`Games::line`].
#[derive(Debug, Default)]
pub struct Games {
    head: Head,
    families: BTreeMap<String, u32>,
    total: u32,
    /// The first moves of every game, packed, one game after the other.
    moves: Vec<u16>,
    /// For every game where it ends in `moves`, and whether its players are under 1000.
    each: Vec<(usize, bool)>,
}

/// What follows each position asked for: its key -> the next moves, each with the games of players
/// under 1000 and of everyone.
#[derive(Debug, Default)]
pub struct Counts(HashMap<u64, HashMap<u16, (u32, u32)>>);

fn key(pos: &Chess) -> u64 {
    pos.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

/// The value of a PGN header line: `[Event "Rated Blitz game"]` gives `Rated Blitz game`.
fn value(line: &[u8]) -> &[u8] {
    let from = line.iter().position(|b| *b == b'"').map_or(0, |i| i + 1);
    let to = line.iter().rposition(|b| *b == b'"').unwrap_or(line.len());
    line.get(from..to).unwrap_or_default()
}

fn number(line: &[u8]) -> Option<u32> {
    std::str::from_utf8(value(line)).ok()?.parse().ok()
}

/// The moves of a PGN move line, without numbers, comments, results and "?!" marks.
fn moves(line: &str) -> impl Iterator<Item = &str> {
    let mut inside = false;
    line.split_ascii_whitespace().filter_map(move |t| {
        if inside || t.starts_with('{') {
            inside = !t.ends_with('}');
            return None;
        }
        let first = t.as_bytes().first()?;
        if first.is_ascii_digit() || *first == b'*' {
            return None;
        }
        Some(t.trim_end_matches(['?', '!']))
    })
}

impl Games {
    /// One line of the file, with or without its line end.
    pub fn line(&mut self, line: &[u8]) {
        let line = line.trim_ascii_end();
        if line.starts_with(b"[Event ") {
            self.head = Head {
                event: value(line).to_vec(),
                ..Head::default()
            };
        } else if line.starts_with(b"[Result ") {
            self.head.finished = matches!(value(line), b"1-0" | b"0-1" | b"1/2-1/2");
        } else if line.starts_with(b"[WhiteElo ") {
            self.head.white = number(line);
        } else if line.starts_with(b"[BlackElo ") {
            self.head.black = number(line);
        } else if line.starts_with(b"[Opening ") {
            if self.head.counts() == Some(true) {
                let name = String::from_utf8_lossy(value(line));
                *self
                    .families
                    .entry(opening_family(&name).trim().to_owned())
                    .or_default() += 1;
                self.total += 1;
            }
        } else if line.starts_with(b"1. ")
            && let Some(under) = self.head.counts()
            && let Ok(text) = std::str::from_utf8(line)
        {
            self.game(text, under);
        }
    }

    fn game(&mut self, text: &str, under: bool) {
        let mut pos = Chess::default();
        for san in moves(text).take(PLIES) {
            let Some(mv) = san.parse::<San>().ok().and_then(|s| s.to_move(&pos).ok()) else {
                break;
            };
            let uci = UciMove::from_move(mv, CastlingMode::Standard);
            self.moves.push(pack(&uci));
            pos.play_unchecked(mv);
        }
        self.each.push((self.moves.len(), under));
    }

    /// Adds the games that another reader took.
    pub fn merge(&mut self, other: Games) {
        let before = self.moves.len();
        self.moves.extend(other.moves);
        let moved = other.each.into_iter().map(|(end, u)| (before + end, u));
        self.each.extend(moved);
        for (family, n) in other.families {
            *self.families.entry(family).or_default() += n;
        }
        self.total += other.total;
    }

    /// Games by players under 1000 that name an opening.
    pub fn total(&self) -> u32 {
        self.total
    }

    /// Games of every level that were looked at.
    pub fn games(&self) -> usize {
        self.each.len()
    }

    /// The openings of the players under 1000 with their games, by name.
    pub fn families(&self) -> &BTreeMap<String, u32> {
        &self.families
    }

    /// Counts what follows each of `positions`, in the `part`-th of `parts` equal shares of the
    /// games: several threads can take a share each and [`Counts::merge`] what they found.
    pub fn follow(&self, positions: &[Fen], part: usize, parts: usize) -> Counts {
        let known = positions.iter().filter_map(Fen::position);
        let mut counts = Counts(known.map(|pos| (key(&pos), HashMap::new())).collect());
        let from = self.each.len() * part / parts.max(1);
        let to = self.each.len() * (part + 1) / parts.max(1);
        let ended = |game: usize| self.each.get(game).map_or(0, |(end, _)| *end);
        let mut start = from.checked_sub(1).map_or(0, ended);
        for (end, under) in self.each.get(from..to).unwrap_or_default() {
            counts.game(self.moves.get(start..*end).unwrap_or_default(), *under);
            start = *end;
        }
        counts
    }
}

impl Counts {
    /// Plays one game through; it counts once at a position, the first time it stands there.
    fn game(&mut self, moves: &[u16], under: bool) {
        let mut pos = Chess::default();
        let mut met: Vec<u64> = Vec::new();
        for packed in moves {
            let here = key(&pos);
            if let Some(next) = self.0.get_mut(&here)
                && !met.contains(&here)
            {
                met.push(here);
                let n = next.entry(*packed).or_default();
                n.0 += u32::from(under);
                n.1 += 1;
            }
            let Some(mv) = unpack(*packed).and_then(|m| m.to_move(&pos).ok()) else {
                return;
            };
            pos.play_unchecked(mv);
        }
    }

    /// Adds what was counted in other games.
    pub fn merge(&mut self, other: Counts) {
        for (position, moves) in other.0 {
            let mine = self.0.entry(position).or_default();
            for (next, n) in moves {
                let sum = mine.entry(next).or_default();
                sum.0 += n.0;
                sum.1 += n.1;
            }
        }
    }

    /// What was played at a position, the most played first: `under` counts players under 1000 only.
    fn next(&self, fen: &Fen, under: bool) -> Vec<(String, u32)> {
        let here = fen.position().and_then(|pos| self.0.get(&key(&pos)));
        let mut out: Vec<(String, u32)> = here
            .into_iter()
            .flatten()
            .map(|(mv, n)| (mv, if under { n.0 } else { n.1 }))
            .filter(|(_, n)| *n > 0)
            .filter_map(|(mv, n)| Some((unpack(*mv)?.to_string(), n)))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// The same as an answer to show: the players under 1000 when at least `enough` of their games
    /// went on from there, else everyone; `None` when even those are too few to say.
    pub fn answers(&self, fen: &Fen, enough: u32) -> Option<Answers> {
        [(Who::Under1000, true), (Who::Everyone, false)]
            .into_iter()
            .map(|(who, under)| {
                let moves = self.next(fen, under);
                Answers {
                    who,
                    games: moves.iter().map(|(_, n)| n).sum(),
                    moves,
                }
            })
            .find(|a| a.games >= enough.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::START_FEN;

    fn game(event: &str, ratings: (u32, u32), result: &str, opening: &str, moves: &str) -> String {
        format!(
            "[Event \"{event}\"]\n[White \"someone\"]\n[Result \"{result}\"]\n[WhiteElo \"{}\"]\n[BlackElo \"{}\"]\n[Opening \"{opening}\"]\n\n{moves} {result}\n\n",
            ratings.0, ratings.1
        )
    }

    fn after(moves: &[&str]) -> Fen {
        moves
            .iter()
            .fold(Fen(START_FEN.to_owned()), |f, m| f.after_uci(m).unwrap())
    }

    fn read(text: &str) -> Games {
        let mut games = Games::default();
        for line in text.split_inclusive('\n') {
            games.line(line.as_bytes());
        }
        games
    }

    fn list(moves: Vec<(String, u32)>) -> String {
        let each: Vec<String> = moves.iter().map(|(m, n)| format!("{m} {n}")).collect();
        each.join(", ")
    }

    const LOW: (u32, u32) = (900, 1000);

    #[test]
    fn s10br_12_counts_the_openings_of_players_under_1000_and_what_follows_a_position() {
        let e4 = after(&["e2e4"]);
        let text = [
            game(
                "Rated Blitz game",
                LOW,
                "1-0",
                "Scandinavian Defense: Mieses-Kotroc Variation",
                "1. e4 { [%clk 0:03:00] } 1... d5 { [%clk 0:03:00] } 2. exd5 Qxd5",
            ),
            game(
                "Rated Rapid game",
                LOW,
                "0-1",
                "King's Pawn Game",
                "1. e4?! { [%eval 0.2] } 1... e5 2. Nf3 Nc6",
            ),
            game(
                "Rated Rapid game",
                LOW,
                "1/2-1/2",
                "King's Pawn Game",
                "1. e4 e5",
            ),
            game(
                "Rated Rapid game",
                (1800, 1700),
                "1-0",
                "Sicilian Defense",
                "1. e4 c5 2. Nf3 d6",
            ),
        ]
        .concat();
        let games = read(&text);
        assert_eq!((games.total(), games.games()), (3, 4));
        let families: Vec<(&str, u32)> = games
            .families()
            .iter()
            .map(|(f, n)| (f.as_str(), *n))
            .collect();
        assert_eq!(
            families,
            [("King's Pawn Game", 2), ("Scandinavian Defense", 1)]
        );
        let (d5, e5) = (after(&["e2e4", "d7d5", "e4d5"]), after(&["e2e4", "e7e5"]));
        let c = games.follow(&[e4.clone(), d5.clone(), e5.clone()], 0, 1);
        assert_eq!(list(c.next(&e4, true)), "e7e5 2, d7d5 1");
        assert_eq!(list(c.next(&e4, false)), "e7e5 2, c7c5 1, d7d5 1");
        assert_eq!(list(c.next(&d5, true)), "d8d5 1");
        // the third game ended there: no move is made up
        assert_eq!(list(c.next(&e5, true)), "g1f3 1");
        let nobody_asked = after(&["e2e4", "c7c5"]);
        assert_eq!(list(c.next(&nobody_asked, false)), "");
    }

    #[test]
    fn s10br_12_leaves_out_bullet_casual_and_unfinished_games_and_those_without_a_rating() {
        let e4 = after(&["e2e4"]);
        let moves = "1. e4 e5 2. Nf3 Nc6";
        let mut text = [
            game("Rated Bullet game", LOW, "1-0", "King's Pawn Game", moves),
            game(
                "Rated UltraBullet tournament https://lichess.org/tournament/x",
                LOW,
                "1-0",
                "King's Pawn Game",
                moves,
            ),
            game("Casual Blitz game", LOW, "1-0", "King's Pawn Game", moves),
            game("Rated Blitz game", LOW, "*", "King's Pawn Game", moves),
            game(
                "Rated Blitz game",
                (999, 1001),
                "1-0",
                "King's Pawn Game",
                moves,
            ),
        ]
        .concat();
        text.push_str("[Event \"Rated Blitz game\"]\n[Result \"1-0\"]\n[WhiteElo \"?\"]\n[BlackElo \"900\"]\n[Opening \"King's Pawn Game\"]\n\n1. e4 e5 1-0\n");
        let games = read(&text);
        assert_eq!(games.total(), 0, "999 and 1001 average 1000: not under it");
        assert_eq!(games.games(), 1);
        let c = games.follow(std::slice::from_ref(&e4), 0, 1);
        assert_eq!(list(c.next(&e4, true)), "");
        assert_eq!(list(c.next(&e4, false)), "e7e5 1");
        // a tournament whose address holds the word is not a bullet game
        let named = game(
            "Rated Rapid tournament https://lichess.org/tournament/bullet1",
            LOW,
            "1-0",
            "King's Pawn Game",
            moves,
        );
        assert_eq!(read(&named).total(), 1);
    }

    #[test]
    fn s10br_12_finds_a_position_by_another_move_order_and_counts_a_game_once() {
        // the Scotch's position, reached by 1. d4
        let scotch = after(&["e2e4", "e7e5", "g1f3", "b8c6", "d2d4"]);
        let text = [
            game(
                "Rated Blitz game",
                LOW,
                "1-0",
                "Scotch Game",
                "1. e4 e5 2. Nf3 Nc6 3. d4 exd4 4. Nxd4 Nxd4",
            ),
            game(
                "Rated Blitz game",
                LOW,
                "1-0",
                "Scotch Game",
                "1. d4 e5 2. e4 Nc6 3. Nf3 d6",
            ),
            // there and back: the same position twice in one game
            game(
                "Rated Blitz game",
                LOW,
                "1-0",
                "Scotch Game",
                "1. e4 e5 2. Nf3 Nc6 3. d4 Nb8 4. Ng1 Nc6 5. Nf3 Nf6",
            ),
        ]
        .concat();
        let c = read(&text).follow(std::slice::from_ref(&scotch), 0, 1);
        assert_eq!(list(c.next(&scotch, true)), "c6b8 1, d7d6 1, e5d4 1");
    }

    #[test]
    fn s10br_12_halves_of_a_file_and_shares_of_the_games_count_the_same_as_the_whole() {
        let e4 = [after(&["e2e4"])];
        let one = |opening: &str, moves: &str| game("Rated Blitz game", LOW, "1-0", opening, moves);
        let first = one("King's Pawn Game", "1. e4 e5 2. Nf3");
        let second = one("French Defense", "1. e4 e6 2. d4");
        let whole = read(&format!("{first}{second}{first}"));
        let mut halves = read(&first);
        halves.merge(read(&format!("{second}{first}")));
        assert_eq!(halves.families(), whole.families());
        assert_eq!((halves.total(), halves.games()), (3, 3));
        let told = "e7e5 2, e7e6 1";
        assert_eq!(list(whole.follow(&e4, 0, 1).next(&e4[0], true)), told);
        assert_eq!(list(halves.follow(&e4, 0, 1).next(&e4[0], true)), told);
        // three games shared out over two threads, and over more threads than there are games
        for parts in [2, 5] {
            let mut all = Counts::default();
            for part in 0..parts {
                all.merge(halves.follow(&e4, part, parts));
            }
            assert_eq!(list(all.next(&e4[0], true)), told, "{parts} parts");
        }
    }

    #[test]
    fn s10br_12_a_move_keeps_its_promotion_when_packed() {
        for uci in ["e2e4", "a1b1", "h8a1", "e7e8q", "b2a1n", "g7g8r", "c2c1b"] {
            let mv: UciMove = uci.parse().unwrap();
            assert_eq!(unpack(pack(&mv)), Some(mv), "{uci}");
        }
        assert_eq!(unpack(0), None);
    }

    #[test]
    fn s10br_12_takes_everyones_games_where_players_under_1000_are_too_few_and_none_where_all_are()
    {
        let e4 = after(&["e2e4"]);
        let low = game(
            "Rated Blitz game",
            LOW,
            "1-0",
            "King's Pawn Game",
            "1. e4 e5",
        );
        let high = game(
            "Rated Blitz game",
            (2000, 1900),
            "1-0",
            "Sicilian Defense",
            "1. e4 c5",
        );
        let c = read(&[low.clone(), low, high.clone(), high.clone(), high].concat()).follow(
            std::slice::from_ref(&e4),
            0,
            1,
        );
        let two = c.answers(&e4, 2).unwrap();
        assert_eq!((two.who, two.games), (Who::Under1000, 2));
        assert_eq!(two.moves, [("e7e5".to_owned(), 2)]);
        let five = c.answers(&e4, 5).unwrap();
        assert_eq!((five.who, five.games), (Who::Everyone, 5));
        assert_eq!(five.moves, [("c7c5".to_owned(), 3), ("e7e5".to_owned(), 2)]);
        assert_eq!(c.answers(&e4, 6), None);
        let ended = after(&["e2e4", "e7e5"]);
        assert_eq!(
            c.answers(&ended, 0),
            None,
            "nothing followed: no answer is made up"
        );
    }
}
