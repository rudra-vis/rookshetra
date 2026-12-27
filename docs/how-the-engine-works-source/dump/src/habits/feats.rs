//! The numbers that describe one legal move to the habit score (Step 10ay). A port of
//! `tools/think/habits/src/main.rs` (`make_ctx`, `make_pre`, `move_feats`, `see`, `threat`) of the
//! study; the golden positions in `data/habits/golden-habits.tsv` hold it to the study's scores.
//! Every square is seen from the side to move (Black's board flipped).

use super::Band;
use shakmaty::uci::UciMove;
use shakmaty::{
    Bitboard, Board, CastlingMode, CastlingSide, Chess, Color, Move, Position, Role, Square,
    attacks,
};

/// Piece, from, to as the habit tables number a move.
pub(super) const NKEY: usize = 6 * 4096;
/// The step between the exact keys of the tables.
pub(super) const EXACT: u64 = 32_768;
/// How many numbers a move can carry.
pub(super) const NF: usize = OFF_FULL + 2;
/// The tables lean on their parent as if it had been seen on this many more turns.
const K: f64 = 20.0;

const ROLES: [Role; 6] = [
    Role::Pawn,
    Role::Knight,
    Role::Bishop,
    Role::Rook,
    Role::Queen,
    Role::King,
];

pub(super) fn ridx(role: Role) -> usize {
    match role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    }
}

/// Pawn 1, knight and bishop 3, rook 5, queen 9; a king is 100 in an exchange.
pub(super) fn val(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

/// A square seen from the mover's side: Black's board is flipped.
fn rel(square: Square, mover: Color) -> usize {
    let at = usize::from(square);
    if mover == Color::White { at } else { at ^ 56 }
}

pub(super) fn rank_rel(square: Square, mover: Color) -> i32 {
    i32::try_from(rel(square, mover) / 8).unwrap_or(0)
}

/// From and to as UCI writes them (castling: the king's squares).
pub(super) fn uci_squares(m: Move) -> (Square, Square) {
    match UciMove::from_move(m, CastlingMode::Standard) {
        UciMove::Normal { from, to, .. } => (from, to),
        _ => (m.to(), m.to()),
    }
}

/// The part of the game: ending first (the pieces other than pawns of both sides add up to 26 or
/// less), else opening (move 12 or earlier), else middlegame. Not `stage_of`.
fn phase(pos: &Chess) -> usize {
    let b = pos.board();
    let pieces = 3 * (b.by_role(Role::Knight).count() + b.by_role(Role::Bishop).count())
        + 5 * b.by_role(Role::Rook).count()
        + 9 * b.by_role(Role::Queen).count();
    if pieces <= 26 {
        2
    } else if pos.fullmoves().get() <= 12 {
        0
    } else {
        1
    }
}

fn material(b: &Board, side: Color) -> i32 {
    let mine = b.by_color(side);
    ROLES
        .iter()
        .take(5)
        .map(|r| val(*r) * i32::try_from((b.by_role(*r) & mine).count()).unwrap_or(0))
        .sum()
}

/// The cheapest piece among `attackers`.
fn least(b: &Board, attackers: Bitboard) -> Option<(Square, Role)> {
    ROLES
        .iter()
        .find_map(|r| (attackers & b.by_role(*r)).first().map(|s| (s, *r)))
}

/// Static exchange on `to`: `side` takes first with the piece on `from` (worth `val(role)` once
/// there), winning `target`; then both sides take back with their cheapest piece as long as it
/// pays. `side`'s net result.
pub(super) fn see(
    b: &Board,
    to: Square,
    from: Square,
    role: Role,
    side: Color,
    target: i32,
) -> i32 {
    let mut gain = [0_i32; 34];
    let mut d = 0_usize;
    let mut occ = b.occupied();
    let mut from_bb = Bitboard::from(from);
    let mut worth = val(role);
    let mut stm = side;
    gain[0] = target;
    loop {
        d += 1;
        gain[d] = worth - gain[d - 1];
        if (-gain[d - 1]).max(gain[d]) < 0 || d >= 32 {
            break;
        }
        occ ^= from_bb;
        stm = !stm;
        let attackers = b.attacks_to(to, stm, occ) & occ & b.by_color(stm);
        match least(b, attackers) {
            Some((s, r)) => {
                from_bb = Bitboard::from(s);
                worth = val(r);
            }
            None => break,
        }
    }
    while d > 1 {
        d -= 1;
        gain[d - 1] = -((-gain[d - 1]).max(gain[d]));
    }
    gain[0]
}

/// What `by` wins by starting to take the piece on `square` (0 if nothing, or if it does not pay).
pub(super) fn threat(b: &Board, square: Square, by: Color) -> i32 {
    let Some(target) = b.role_at(square) else {
        return 0;
    };
    let attackers = b.attacks_to(square, by, b.occupied()) & b.by_color(by);
    match least(b, attackers) {
        Some((s, r)) => see(b, square, s, r, by, val(target)).max(0),
        None => 0,
    }
}

fn vbucket(v: i32) -> usize {
    match v {
        i32::MIN..=1 => 0,
        2..=3 => 1,
        4..=5 => 2,
        _ => 3,
    }
}

fn see_bucket(v: i32) -> usize {
    match v {
        i32::MIN..=-9 => 0,
        -8..=-5 => 1,
        -4..=-3 => 2,
        -2..=-1 => 3,
        0 => 4,
        1..=2 => 5,
        3..=4 => 6,
        5..=8 => 7,
        _ => 8,
    }
}

// where each kind of number stands in the weights of a band (the study's `OFF_*`)
const OFF_ID: usize = 0;
const OFF_FROM: usize = OFF_ID + 1152;
const OFF_CAP: usize = OFF_FROM + 1152;
const OFF_SEE: usize = OFF_CAP + 30;
const OFF_HNEW: usize = OFF_SEE + 18;
const OFF_HKEEP: usize = OFF_HNEW + 4;
const OFF_ESC: usize = OFF_HKEEP + 4;
const OFF_THR: usize = OFF_ESC + 4;
const OFF_FORK: usize = OFF_THR + 4;
const OFF_CHECK: usize = OFF_FORK + 1;
const OFF_RESP: usize = OFF_CHECK + 3;
const OFF_INCHK: usize = OFF_RESP + 4;
const OFF_OWN: usize = OFF_INCHK + 3;
const OFF_MISC: usize = OFF_OWN + 2;
const OFF_TRADE: usize = OFF_MISC + 5;
const OFF_DENSE: usize = OFF_TRADE + 3;
const OFF_SEEP: usize = OFF_DENSE + 5;
const OFF_DEST: usize = OFF_SEEP + 108;
const OFF_MOB: usize = OFF_DEST + 54;
const OFF_MOBD: usize = OFF_MOB + 30;
const OFF_KZ: usize = OFF_MOBD + 18;
const OFF_CHKP: usize = OFF_KZ + 12;
const OFF_THRP: usize = OFF_CHKP + 12;
const OFF_PASS: usize = OFF_THRP + 6;
const OFF_RESPPH: usize = OFF_PASS + 8;
const OFF_BALSEE: usize = OFF_RESPPH + 12;
const OFF_FULL: usize = OFF_BALSEE + 9;

/// What the last two moves of the game say about the turn.
pub(super) struct Ctx {
    ofull: Option<u64>,
    pfull: Option<u64>,
    mover: Color,
    phase: usize,
    okey: Option<usize>,
    pkey: Option<usize>,
    opp_to: Option<Square>,
    opp_capture: bool,
    own_last: Option<(Square, Square)>,
}

/// A context move (piece standing there after it, its to-square) seen from `mover`'s side.
fn ctx_key(m: Move, mover: Color) -> usize {
    let (_, to) = uci_squares(m);
    ridx(m.promotion().unwrap_or(m.role())) * 64 + rel(to, mover)
}

/// A context move in full (piece standing there after it, from, to) seen from `mover`'s side.
fn full_key(m: Move, mover: Color) -> u64 {
    let (from, to) = uci_squares(m);
    let key =
        ridx(m.promotion().unwrap_or(m.role())) * 4096 + rel(from, mover) * 64 + rel(to, mover);
    u64::try_from(key).unwrap_or(0)
}

impl Ctx {
    /// `opp` is the other side's last move, `own` the mover's.
    pub(super) fn of(pos: &Chess, opp: Option<Move>, own: Option<Move>) -> Ctx {
        let mover = pos.turn();
        Ctx {
            ofull: opp.map(|m| full_key(m, mover)),
            pfull: own.map(|m| full_key(m, mover)),
            mover,
            phase: phase(pos),
            okey: opp.map(|m| ctx_key(m, mover)),
            pkey: own.map(|m| ctx_key(m, mover)),
            opp_to: opp.map(|m| uci_squares(m).1),
            opp_capture: opp.is_some_and(|m| m.is_capture()),
            own_last: own.map(uci_squares),
        }
    }
}

/// What is true of the position before any move.
pub(super) struct Pre {
    own_threat: [i32; 64],
    opp_threat: [i32; 64],
    /// The mover's points of material less the other side's.
    pub(super) balance: i32,
    pub(super) their_king: Option<Square>,
    in_check: bool,
}

impl Pre {
    pub(super) fn of(pos: &Chess) -> Pre {
        let b = pos.board();
        let mover = pos.turn();
        let mut own_threat = [0_i32; 64];
        let mut opp_threat = [0_i32; 64];
        for sq in b.by_color(mover) & !b.by_role(Role::King) {
            if let Some(cell) = own_threat.get_mut(usize::from(sq)) {
                *cell = threat(b, sq, !mover);
            }
        }
        for sq in b.by_color(!mover) & !b.by_role(Role::King) {
            if let Some(cell) = opp_threat.get_mut(usize::from(sq)) {
                *cell = threat(b, sq, mover);
            }
        }
        Pre {
            own_threat,
            opp_threat,
            balance: material(b, mover) - material(b, !mover),
            their_king: b.king_of(!mover),
            in_check: pos.is_check(),
        }
    }

    /// What the other side wins by taking the mover's piece on `square`.
    pub(super) fn own(&self, square: Square) -> i32 {
        self.own_threat
            .get(usize::from(square))
            .copied()
            .unwrap_or(0)
    }

    fn opp(&self, square: Square) -> i32 {
        self.opp_threat
            .get(usize::from(square))
            .copied()
            .unwrap_or(0)
    }
}

/// The key of a move in the tables: piece, from, to, seen from the mover's side.
fn key_of(role: Role, from: Square, to: Square, mover: Color) -> usize {
    ridx(role) * 4096 + rel(from, mover) * 64 + rel(to, mover)
}

/// The numbers of the move `m` in `pos`, as (place in the weights, value), cleared first.
pub(super) fn move_feats(
    pos: &Chess,
    ctx: &Ctx,
    pre: &Pre,
    m: Move,
    band: &Band,
    out: &mut Vec<(u16, f32)>,
) {
    out.clear();
    let mover = ctx.mover;
    let opp = !mover;
    let b = pos.board();
    let (uf, ut) = uci_squares(m);
    let role = m.role();
    let pr = ridx(role);
    let (fr, tr) = (rel(uf, mover), rel(ut, mover));
    let ph = ctx.phase;
    let mut push = |i: usize, v: f32| out.push((u16::try_from(i).unwrap_or(u16::MAX), v));
    push(OFF_ID + (ph * 6 + pr) * 64 + tr, 1.0);
    push(OFF_FROM + (ph * 6 + pr) * 64 + fr, 1.0);
    let mut after = pos.clone();
    after.play_unchecked(m);
    let ab = after.board();
    let stand = if m.is_castle() { ut } else { m.to() };
    let promo_gain = m.promotion().map_or(0, |r| val(r) - 1);
    let on_square = m.promotion().unwrap_or(role);
    let see_v = if m.is_castle() {
        0
    } else if let Some(taken) = m.capture() {
        see(b, m.to(), uf, on_square, mover, val(taken) + promo_gain)
    } else {
        promo_gain - threat(ab, stand, opp)
    };
    push(
        OFF_SEE + see_bucket(see_v) * 2 + usize::from(m.is_capture()),
        1.0,
    );
    if let Some(taken) = m.capture() {
        push(OFF_CAP + ridx(taken) * 6 + pr, 1.0);
    }
    let (mut newv, mut keepv) = (0, 0);
    for sq in ab.by_color(mover) & !ab.by_role(Role::King) {
        if sq == stand {
            continue;
        }
        let t = threat(ab, sq, opp);
        if t > 0 {
            if pre.own(sq) > 0 {
                keepv = keepv.max(t);
            } else {
                newv = newv.max(t);
            }
        }
    }
    if newv > 0 {
        push(OFF_HNEW + vbucket(newv), 1.0);
    }
    if keepv > 0 {
        push(OFF_HKEEP + vbucket(keepv), 1.0);
    }
    let esc = pre.own(uf);
    if esc > 0 && !m.is_castle() {
        push(OFF_ESC + vbucket(esc), 1.0);
    }
    let (mut thr, mut nthr, mut anynew) = (0, 0, false);
    for sq in ab.by_color(opp) & !ab.by_role(Role::King) {
        let t = threat(ab, sq, mover);
        if t > 0 {
            nthr += 1;
            if pre.opp(sq) == 0 {
                thr = thr.max(t);
                anynew = true;
            }
        }
    }
    if thr > 0 {
        push(OFF_THR + vbucket(thr), 1.0);
    }
    if anynew && nthr >= 2 {
        push(OFF_FORK, 1.0);
    }
    if after.is_check() {
        push(OFF_CHECK, 1.0);
        if after.is_checkmate() {
            push(OFF_CHECK + 1, 1.0);
        }
    } else if after.is_stalemate() {
        push(OFF_CHECK + 2, 1.0);
    }
    if let Some(oto) = ctx.opp_to {
        let resp = |k: usize, push: &mut dyn FnMut(usize, f32)| {
            push(OFF_RESP + k, 1.0);
            push(OFF_RESPPH + k * 3 + ph, 1.0);
        };
        if m.is_capture() && m.to() == oto {
            resp(usize::from(!ctx.opp_capture), &mut push);
        }
        if !m.is_castle() && b.color_at(oto) == Some(opp) && b.attacks_from(oto).contains(uf) {
            resp(2, &mut push);
        }
        if ab.color_at(oto) == Some(opp) && ab.attacks_from(stand).contains(oto) {
            resp(3, &mut push);
        }
    }
    if pre.in_check {
        let k = if role == Role::King {
            0
        } else if m.is_capture() {
            1
        } else {
            2
        };
        push(OFF_INCHK + k, 1.0);
    }
    if let Some((pf, pt)) = ctx.own_last
        && uf == pt
    {
        push(OFF_OWN, 1.0);
        if ut == pf {
            push(OFF_OWN + 1, 1.0);
        }
    }
    match m.castling_side() {
        Some(CastlingSide::KingSide) => push(OFF_MISC, 1.0),
        Some(CastlingSide::QueenSide) => push(OFF_MISC + 1, 1.0),
        None => {}
    }
    match m.promotion() {
        Some(Role::Queen) => push(OFF_MISC + 2, 1.0),
        Some(_) => push(OFF_MISC + 3, 1.0),
        None => {}
    }
    if role != Role::Pawn && role != Role::King && rank_rel(ut, mover) < rank_rel(uf, mover) {
        push(OFF_MISC + 4, 1.0);
    }
    let bal = if pre.balance <= -2 {
        0
    } else if pre.balance >= 2 {
        2
    } else {
        1
    };
    if m.is_capture() && see_v == 0 {
        push(OFF_TRADE + bal, 1.0);
    }
    // what a person checks, per piece
    let capb = usize::from(m.is_capture());
    push(OFF_SEEP + (see_bucket(see_v) * 2 + capb) * 6 + pr, 1.0);
    let occ_after = ab.occupied();
    let natt = (ab.attacks_to(stand, opp, occ_after) & ab.by_color(opp))
        .count()
        .min(2);
    let ndef = (ab.attacks_to(stand, mover, occ_after) & ab.by_color(mover))
        .count()
        .min(2);
    push(OFF_DEST + (natt * 3 + ndef) * 6 + pr, 1.0);
    let hits = ab.attacks_from(stand);
    let mob = hits.count();
    let mb = match mob {
        0..=2 => 0,
        3..=5 => 1,
        6..=8 => 2,
        9..=12 => 3,
        _ => 4,
    };
    push(OFF_MOB + pr * 5 + mb, 1.0);
    let before = b.attacks_from(uf).count();
    let md = if mob < before {
        0
    } else if mob == before {
        1
    } else {
        2
    };
    push(OFF_MOBD + pr * 3 + md, 1.0);
    if let Some(tk) = pre.their_king {
        let near = (hits & attacks::king_attacks(tk)).count();
        if near >= 1 {
            push(OFF_KZ + pr * 2 + usize::from(near >= 2), 1.0);
        }
    }
    if after.is_check() {
        push(OFF_CHKP + pr * 2 + usize::from(see_v < 0), 1.0);
    }
    if thr > 0 {
        push(OFF_THRP + pr, 1.0);
    }
    if role == Role::Pawn && m.promotion().is_none() {
        let file = i32::from(u8::from(ut.file()));
        let r = rank_rel(ut, mover);
        let blocked = (ab.by_role(Role::Pawn) & ab.by_color(opp))
            .into_iter()
            .any(|q| (i32::from(u8::from(q.file())) - file).abs() <= 1 && rank_rel(q, mover) > r);
        if !blocked {
            push(OFF_PASS + usize::try_from(r).unwrap_or(0), 1.0);
        }
    }
    let sgn = match see_v {
        i32::MIN..=-1 => 0,
        0 => 1,
        _ => 2,
    };
    push(OFF_BALSEE + bal * 3 + sgn, 1.0);
    let forward = (rank_rel(ut, mover) - rank_rel(uf, mover)) as f32 / 7.0;
    if forward != 0.0 {
        push(OFF_DENSE, forward);
    }
    if let Some(tk) = pre.their_king {
        let closer = uf.distance(tk) as f32 - ut.distance(tk) as f32;
        if closer != 0.0 {
            push(OFF_DENSE + 1, closer / 7.0);
        }
    }
    let key = key_of(role, uf, ut, mover);
    let rsq = band.rate(ph, key);
    push(OFF_DENSE + 2, rsq.ln() as f32);
    let exact = |context: Option<u64>| context.map(|c| c * EXACT + u64::try_from(key).unwrap_or(0));
    if let Some(ok) = ctx.okey {
        let (made, possible) = band.reply(ok * NKEY + key);
        let r = (f64::from(made) + K * rsq) / (f64::from(possible) + K);
        push(OFF_DENSE + 3, (r / rsq).ln() as f32);
        if let Some((m2, p2)) = exact(ctx.ofull).and_then(|k| band.exact_reply(k)) {
            let r2 = (f64::from(m2) + K * r) / (f64::from(p2) + K);
            push(OFF_FULL, (r2 / r).ln() as f32);
        }
    }
    if let Some(pk) = ctx.pkey {
        let (made, possible) = band.follow(pk * NKEY + key);
        let r = (f64::from(made) + K * rsq) / (f64::from(possible) + K);
        push(OFF_DENSE + 4, (r / rsq).ln() as f32);
        if let Some((m2, p2)) = exact(ctx.pfull).and_then(|k| band.exact_follow(k)) {
            let r2 = (f64::from(m2) + K * r) / (f64::from(p2) + K);
            push(OFF_FULL + 1, (r2 / r).ln() as f32);
        }
    }
}

pub(super) fn phase_of(pos: &Chess) -> usize { phase(pos) }
#[allow(clippy::type_complexity)]
pub(super) fn counts_of(pos: &Chess, opp: Option<Move>, m: Move, band: &Band) -> (f64, (u32, u32), Option<(u32, u32)>) {
    let ctx = Ctx::of(pos, opp, None);
    let (uf, ut) = uci_squares(m);
    let key = key_of(m.role(), uf, ut, ctx.mover);
    let rate = band.rate(ctx.phase, key);
    let reply = ctx.okey.map_or((0, 0), |ok| band.reply(ok * NKEY + key));
    let exact = ctx.ofull.and_then(|c| band.exact_reply(c * EXACT + key as u64));
    (rate, reply, exact)
}
