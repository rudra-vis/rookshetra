import type { ReactNode } from 'react';
import { Link } from 'react-router';
import type { AnalysisProgress, ApiError, BoardPicture, GameReview, ReviewMove, Trap } from '../api/client';
import { Icon, type IconName } from '../look/icons';
import { pointerEnters, pointerLeaves, pointerMoves } from '../look/pointedAt';
import { Shows } from '../look/Shows';
import { Problem } from './Feedback';
import { describeResult } from './Games';
import { GRADE_NAME } from './grades';
import { moveName } from './CardInfo';
import type { CardShows } from './cardChoice';
import { durationWords } from './cardFacts';
import { type CardLines, firstLine, type LineAt, type LineName, lineNumbers, moveNumber, numberedLine, SHOWN } from './cardLines';
import { moveTimes } from './moveSets';
import { GradeBadge, moveLabel } from './PlayBoard';
import { gameDay, plural } from './words';

/** One sentence and a 0 to 1 fraction for an analysis event. */
export function describeAnalysis(p: AnalysisProgress | null): { text: string; fraction: number } {
  if (p === null) {
    return { text: 'Starting the chess engine…', fraction: 0 };
  }
  switch (p.kind) {
    case 'analysing':
      return {
        text: `Checking every move: ${p.done} of ${p.total}`,
        fraction: p.total === 0 ? 0 : (p.done / p.total) * 0.8,
      };
    case 'finding_puzzles':
      return {
        text: p.total === 0 ? 'Looking for puzzles in your mistakes…' : `Looking for puzzles in your mistakes: ${p.done} of ${p.total}`,
        fraction: 0.8 + (p.total === 0 ? 0 : (p.done / p.total) * 0.2),
      };
    case 'finished':
      return { text: 'Done.', fraction: 1 };
    case 'failed':
      return { text: p.error.message, fraction: 0 };
  }
}

function Analysing({ progress }: { progress: AnalysisProgress | null }) {
  const { text, fraction } = describeAnalysis(progress);
  const percent = Math.round(fraction * 100);
  return (
    <>
      <p role="status">{text}</p>
      <div role="progressbar" aria-label="Analysis progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} className="prog">
        <i style={{ width: `${percent}%` }} />
      </div>
    </>
  );
}

/** The letter of the piece a move moved ('N' in "Nf3"), as the sprite's name ('n'); a castle is the king. */
export function pieceOfSan(san: string): string {
  const first = san.charAt(0);
  if (first === 'O') {
    return 'k';
  }
  return 'NBRQK'.includes(first) ? first.toLowerCase() : 'p';
}


/** What the card at the top shows: its first line, its heading, the body, and the big piece standing in its corner. */
export interface CardView {
  k: ReactNode;
  h: string;
  /** The heading's test id. */
  hid?: string;
  body: ReactNode;
  piece: string;
  /** What stands at the right end of the card's first line: the date on the first card. */
  end?: ReactNode;
}

/** The heading of an analysed game's first card: where it was decided, else how it ended. */
function firstHeading(review: GameReview, shows: CardShows): string {
  const g = review.game;
  const turn = shows.turning ? review.turning_point : null;
  const outcome = describeResult(g);
  if (turn !== null) {
    return g.study || (outcome !== 'Won' && outcome !== 'Lost') ? `Turned at move ${String(turn.number)}` : `${outcome} at move ${String(turn.number)}`;
  }
  if (g.study) {
    return outcome === g.result ? `The game ended ${g.result}.` : outcome;
  }
  return outcome === 'Won' ? 'You won' : outcome === 'Lost' ? 'You lost' : outcome === 'Drew' ? 'A draw' : outcome;
}

/** What the card needs to show things on the board: the move that stands there, and what was pointed at or pressed. */
export interface OnBoard {
  /** The lines the card has moves of. */
  lines: CardLines;
  /** The move on the board: the one pointed at or played by a sentence, else the pressed one. */
  at: LineAt | null;
  /** The move that was pressed and stays. */
  pressed: LineAt | null;
  onPoint: (at: LineAt | null) => void;
  onPress: (at: LineAt | null) => void;
  onShow: (picture: BoardPicture | null) => void;
  /** Opens a line in Explore. The example of the help window has none: nothing leads out of it. */
  onExplore?: (of: LineName) => void;
}

/** The first moves of a line as buttons: pointing at one shows its position on the board, a press keeps it there. */
function Moves({ of, label, on }: { of: LineName; label: string; on: OnBoard }) {
  const line = on.lines[of];
  if (line === undefined) {
    return null;
  }
  const shown = line.steps.slice(0, SHOWN);
  const numbers = lineNumbers(line.number, line.color, shown.length);
  return (
    <div className="steps" role="group" aria-label={label}>
      {shown.map((s, i) => {
        const pressed = on.pressed?.of === of && on.pressed.i === i;
        const here = on.at?.of === of && on.at.i === i;
        return (
          <span key={`${s.uci}${String(i)}`} className="nb">
            {numbers[i] !== '' && <span>{numbers[i]}</span>}
            <button
              type="button"
              aria-pressed={pressed}
              data-here={here ? 'true' : undefined}
              onPointerEnter={(e) => pointerEnters(e, () => on.onPoint({ of, i }))}
              onPointerMove={(e) => pointerMoves(e, () => on.onPoint({ of, i }))}
              onPointerLeave={() => pointerLeaves(() => on.onPoint(null))}
              onClick={() => on.onPress(pressed ? null : { of, i })}
            >
              {s.san}
            </button>
          </span>
        );
      })}
    </div>
  );
}

/**
 * One line under all the moves of the card: how to use them, or what the move on the board does and how much of its
 * line there is. A long line is for Explore; a whole mate has its own button in the box.
 */
function Foot({ mate, on }: { mate: boolean; on: OnBoard }) {
  const first = firstLine(on.lines);
  const { onExplore } = on;
  if (first === null || onExplore === undefined) {
    return null;
  }
  const line = on.at === null ? undefined : on.lines[on.at.of];
  const step = on.at === null ? undefined : line?.steps[on.at.i];
  const of = on.at !== null && step !== undefined ? on.at.of : first;
  const opens = on.lines[of];
  const long = line !== undefined && step !== undefined && line.total > SHOWN;
  const words = long ? `See all ${String(line.total)} in Explore` : 'Open in Explore';
  const link = opens !== undefined && !(mate && of === 'better') && (
    <button type="button" className="engine-line" aria-label={`${words}: ${numberedLine(opens.number, opens.color, opens.steps.slice(0, SHOWN).map((s) => s.san))}`} onClick={() => onExplore(of)}>
      {words}
    </button>
  );
  return (
    // a sentence that plays its moves changes this line with each of them: a screen reader hears only a pressed one
    <p className="rc-foot step-says" aria-live={on.at !== null && on.pressed === null ? 'off' : undefined}>
      {on.at === null || line === undefined || step === undefined ? (
        'Point at a move to see it on the board. '
      ) : (
        <>
          <b>{`${moveNumber(line.number, line.color, on.at.i)} ${step.san}`}</b>
          {step.does === null ? ' ' : ` ${step.does} `}
          {long && (
            <>
              <br />
              {`Move ${String(on.at.i + 1)} of ${String(line.total)}. `}
            </>
          )}
        </>
      )}
      {link}
    </p>
  );
}

/** The parts of a move's card, each by its name (Step 10br): where the game stands, your chance, Why, Better, Can you take it. */
export function CardParts({ move, trap, on }: { move: ReviewMove; trap: Trap | null; on: OnBoard }) {
  const card = move.explanation;
  if (card === null) {
    return null;
  }
  const { film } = card;
  const mate = move.better?.mate === true;
  return (
    <>
      <p className="card-main card-situation">{card.situation}</p>
      <p className="card-numbers">
        <b>{card.chance}</b> <span>{card.score}</span>
      </p>
      {card.note !== null && <p className="small card-note">{card.note}</p>}
      {card.main !== null && (
        <p className="rc-p card-main">
          {card.why && (
            <>
              <b>Why:</b>{' '}
            </>
          )}
          {/* another move's sentence is another one: a film that plays stops with it */}
          <Shows key={move.ply} picture={card.main_show} film={film?.steps.length ?? 0} onShow={on.onShow} onFrame={(i) => on.onPoint(i === null || film === null ? null : { of: film.better ? 'better' : 'after', i })}>
            {card.main}
          </Shows>
        </p>
      )}
      {on.lines.after !== undefined && (
        <div className="route">
          <Moves of="after" label="What follows" on={on} />
        </div>
      )}
      {card.fix !== null && (
        <div className="rc-box card-fix">
          <p>
            <b>Better:</b> {card.fix}
          </p>
          {on.lines.better !== undefined && (
            <div className="route">
              <Moves of="better" label="The better line" on={on} />
            </div>
          )}
          {mate && on.onExplore !== undefined && (
            <button type="button" className="rc-all" onClick={() => on.onExplore?.('better')}>
              <Icon name="explore" />
              See the whole mate in Explore
            </button>
          )}
        </div>
      )}
      {card.little !== null && (
        <div className="rc-box card-little">
          <p>
            <b>A little better:</b> {`${card.little.san}. ${card.little.why}`}
          </p>
        </div>
      )}
      {trap !== null && (
        <div className="route trap" data-testid="trap">
          <p className="rc-p">
            <b>{trap.lead}</b>
            {trap.text}
          </p>
          <Moves of="trap" label="Why not" on={on} />
        </div>
      )}
      <Foot mate={mate} on={on} />
    </>
  );
}

/** The card for the move being shown: the grade as its heading, then the app's own words. */
function moveCard(review: GameReview, move: ReviewMove, trap: Trap | null, on: OnBoard): { h: string; body: ReactNode } {
  const card = move.explanation;
  if (card !== null) {
    return { h: card.verdict.split(':')[0] ?? card.verdict, body: <CardParts move={move} trap={trap} on={on} /> };
  }
  if (move.grade !== null) {
    return { h: GRADE_NAME[move.grade], body: <p>{`${moveName(move)}: ${GRADE_NAME[move.grade]}.`}</p> };
  }
  return { h: move.mine && review.analysed ? 'A good move' : moveName(move), body: <p>{moveName(move)}{move.mine && review.analysed ? ': a good move.' : '.'}</p> };
}

/** What the card says, in all of its states. */
export function reviewCard({
  review,
  move,
  shows,
  running,
  analysing,
  failure,
  busy,
  onAnalyse,
  trap,
  on,
  tabs,
  tabBody,
}: {
  review: GameReview;
  move: ReviewMove | null;
  shows: CardShows;
  running: boolean;
  analysing: AnalysisProgress | 'idle' | null;
  failure: ApiError | null;
  /** Why the engine did not start at once; not a fault, so it is told in plain words (Step 10bp). */
  busy: string | null;
  onAnalyse: () => void;
  /** Why a capture after this move is not free, or was not (Step 10bq). */
  trap: Trap | null;
  /** What the card shows on the board. */
  on: OnBoard;
  /** The Moves and Stats tabs of the first card, and what the chosen one holds (Step 10bm). */
  tabs: ReactNode;
  tabBody: ReactNode;
}): CardView {
  const g = review.game;
  const colour = g.my_color === 'black' ? 'b' : 'w';
  const date = <span className="rv-date">{gameDay(g.played_at)}</span>;
  if (!review.analysed) {
    return {
      k: move === null ? tabs : <span className="when">{moveName(move)}</span>,
      ...(move === null ? { end: date } : {}),
      h: running ? 'Analysing now' : 'Not analysed yet',
      body: (
        <>
          {running ? (
            <>
              <p>The chess engine is looking at every move. Your mistakes and puzzles show up here by themselves. You can step through the moves meanwhile.</p>
              <Analysing progress={analysing === 'idle' ? null : analysing} />
            </>
          ) : (
            <>
              {review.queue_ahead !== null && <p className="waiting">{`Waiting for analysis (${plural(review.queue_ahead, 'game', 'games')} ahead)`}</p>}
              <p>The chess engine has not looked at this game. Analyse it to see which of your moves were mistakes, and to get puzzles from them.</p>
              <div className="row">
                <button type="button" className="btn" onClick={onAnalyse}>
                  Analyse this game
                </button>
              </div>
              {busy !== null && (
                <p role="status" className="waiting">
                  {busy}
                </p>
              )}
            </>
          )}
          {failure && <Problem error={failure} onRetry={onAnalyse} />}
          {move === null && tabBody}
        </>
      ),
      piece: `${colour}k`,
    };
  }
  if (move === null) {
    return { k: tabs, end: date, h: firstHeading(review, shows), body: tabBody, piece: `${colour}k` };
  }
  const c = moveCard(review, move, trap, on);
  // whose move it was, and what it took in a game with clocks; what was left stands beside the board (Step 10br)
  const took = moveTimes(review).get(move.ply);
  const whose = g.study || g.my_color === null ? null : move.mine ? 'your move' : 'their move';
  return {
    k: (
      <>
        {move.grade !== null && <GradeBadge grade={move.grade} />}
        {/* a part that has no room on this line falls under it and is not seen: never half a word */}
        <span className="when rv-top">
          <span>{moveLabel(move.ply + 1, move.san)}</span>
          {whose !== null && (
            <span className="rv-whose" data-short={move.mine ? ' · yours' : ' · theirs'}>
              <span>{` · ${whose}`}</span>
            </span>
          )}
          {took !== undefined && <span>{` · ${durationWords(took)}`}</span>}
        </span>
      </>
    ),
    h: c.h,
    body: c.body,
    piece: `${move.color === 'white' ? 'w' : 'b'}${pieceOfSan(move.san)}`,
  };
}

/** A link in the small window that opens the games list again, with its words. */
export function BackLink({ to, label, about, icon = 'games' }: { to: string; label: string; about?: string; icon?: IconName }) {
  return (
    <Link className="menu1" to={to}>
      <Icon name={icon} />
      <span>
        {label}
        {about !== undefined && <small>{about}</small>}
      </span>
    </Link>
  );
}
