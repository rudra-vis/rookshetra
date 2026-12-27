import { type ReactNode, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import type { ReviewGrade, TodayPage } from '../api/client';
import { Banner } from '../look/Banner';
import { Art } from '../look/Sprite';
import { FetchButton, FetchStatus } from './FetchGames';
import { GRADE_TEXT_MARK } from './grades';
import { useImportFile } from './ImportFile';
import { endSession, startSession, useTodaySession } from './todaySession';
import { datedLine, dayText, plural } from './words';
import './today.css';

const WORDS = ['Nothing', 'One', 'Two', 'Three'];

/** "Wednesday 16 December" from the day the page was made for (2026-12-16). */
function longDate(iso: string): string {
  const d = new Date(`${iso}T12:00:00`);
  if (Number.isNaN(d.getTime())) {
    return iso;
  }
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long' }).formatToParts(d).find((p) => p.type === type)?.value ?? '';
  return `${part('weekday')} ${part('day')} ${part('month')}`;
}


/** The end of a session: what was walked through, and the way back (shown at once, with no loading). */
export function SessionDone({ summary }: { summary: string }) {
  return (
    <div className="page fill">
      <div className="wq one">
        <section className="sq hero won" aria-labelledby="done-h">
          <div className="in">
            <h1 id="done-h">Done for today</h1>
            <p>{summary}.</p>
            <div className="foot">
              <div className="row">
                <button type="button" className="btn" onClick={endSession}>
                  Back to Today
                </button>
                <Link className="btn alt" to="/dashboard" onClick={endSession}>
                  See my progress
                </Link>
              </div>
            </div>
          </div>
          <Banner />
        </section>
      </div>
    </div>
  );
}

type Mode = 'todo' | 'done' | 'rest';

/** One square of the day: its number and name, a heading, what it is about, and what to press. */
function Tile({
  n,
  name,
  piece,
  mode,
  heading,
  children,
  meta,
  dots,
  action,
}: {
  n: number;
  name: string;
  piece: string;
  mode: Mode;
  heading: string;
  children: ReactNode;
  meta?: ReactNode;
  dots?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <section className={`sq ${mode === 'todo' ? '' : mode}`} aria-label={`Part ${n}: ${name}`}>
      <div className="in">
        <div className="kick">
          <span className="num">{mode === 'done' ? '✓' : n}</span>
          {name}
        </div>
        <h2>{heading}</h2>
        <p>{children}</p>
        {meta && <p className="meta">{meta}</p>}
        <div className="foot">
          {dots}
          {action && <div className="row">{action}</div>}
        </div>
      </div>
      <Art piece={piece} />
    </section>
  );
}

/** The moves' number alone: "19" from "19... gxf4". */
function moveNumber(label: string): string {
  return String(Number.parseInt(label, 10) || '');
}

/** Today (Step 10t, new look 10ax): one dark square that starts the day and three parts to do. */
export function Today({ page, accounts }: { page: TodayPage; accounts: string }) {
  const navigate = useNavigate();
  const session = useTodaySession();
  const imp = useImportFile({ className: 'btn quiet' });
  // the next game, shown after the first one was looked at: it lasts as long as this page is open
  const [another, setAnother] = useState(false);
  if (session?.done) {
    return <SessionDone summary={session.summary} />;
  }

  const r = page.reviews;
  // old mistakes, and the openings that were learned: both wait longer each time they go well
  const mistakes = r.puzzles + r.endgames + r.lines;
  const due = mistakes + r.lessons;
  const nw = page.new_puzzles;
  const game = page.game;
  const looked = page.games_today;
  const firstOf = (kinds: string[]) => page.steps.find((s) => kinds.includes(s.kind));
  const newLeft = nw ? nw.ids.length - nw.done : 0;
  const newDone = nw !== null && newLeft <= 0;
  const gameDone = looked > 0;

  // the parts that have something in them, and which of those are finished
  const live = [due > 0, nw !== null, game !== null || gameDone];
  const finished = [false, newDone, gameDone];
  const left = live.filter((l, i) => l && !finished[i]).length;
  const done = live.filter((l, i) => l && finished[i]).length;
  const nextPart = live.findIndex((l, i) => l && !finished[i]) + 1;
  const started = (nw?.done ?? 0) > 0 || gameDone;

  // a game looked at is not walked again; a puzzle answered is already out of the steps
  const steps = page.steps.filter((s) => !(s.kind === 'game' && gameDone));
  const begin = () => {
    const first = steps[0];
    if (first) {
      startSession(steps, page.done_line);
      void navigate(first.to);
    }
  };

  let heroTitle: string;
  let heroText: string;
  let heroButtons: ReactNode;
  if (live.every((l) => !l)) {
    heroTitle = 'Nothing to do today';
    heroText = 'Nothing is due, and there is no new puzzle or game to look at. Fetch new games, or play one.';
    heroButtons = (
      <Link className="btn" to="/play">
        Play a game
      </Link>
    );
  } else if (left === 0) {
    const bits = [nw ? `solved ${nw.done}` : null, gameDone ? `looked at ${plural(looked, 'game', 'games')}` : null].filter(Boolean);
    heroTitle = 'Done for today';
    heroText = `${bits.length > 0 ? `You ${bits.join(' and ')}. ` : ''}Tomorrow brings five new puzzles.`;
    heroButtons = (
      <>
        <Link className="btn" to="/dashboard">
          See my progress
        </Link>
        <Link className="btn alt" to="/play">
          Play a game
        </Link>
      </>
    );
  } else {
    heroTitle = done > 0 ? `${WORDS[done]} done, ${(WORDS[left] ?? '').toLowerCase()} to go` : `${WORDS[left]} ${left === 1 ? 'thing' : 'things'} to train today`;
    heroText = started
      ? `You are on part ${nextPart}. Everything you answered is saved.`
      : `Every position comes from your own games${r.lessons > 0 ? ', or from an opening you learned' : ''}. ${left === 1 ? 'Finish it' : left === 2 ? 'Finish both' : 'Finish all three'} and you are done for the day.`;
    heroButtons = (
      <button type="button" className="btn" onClick={begin} disabled={steps.length === 0} data-tip={plural(steps.length, 'step', 'steps')}>
        {started ? `Go on with part ${nextPart}` : 'Start training'}
      </button>
    );
  }

  // part 1: the old mistakes that are due
  const reviewStep = firstOf(['review', 'endgames', 'line', 'lesson']);
  const kinds: ReactNode[] = [];
  if (r.puzzles > 0) {
    const first = firstOf(['review']);
    kinds.push(first ? <Link to={first.to}>{plural(r.puzzles, 'puzzle', 'puzzles')}</Link> : plural(r.puzzles, 'puzzle', 'puzzles'));
  }
  if (r.endgames > 0) {
    kinds.push(<Link to="/play">{plural(r.endgames, 'endgame drill', 'endgame drills')}</Link>);
  }
  if (r.lines > 0) {
    kinds.push(<Link to="/puzzles">{plural(r.lines, 'opening line', 'opening lines')}</Link>);
  }
  if (r.lessons > 0) {
    const first = firstOf(['lesson']);
    const text = plural(r.lessons, 'opening', 'openings');
    kinds.push(first ? <Link to={first.to}>{text}</Link> : text);
  }
  const kindList = kinds.map((k, i) => (
    // the kinds never change order, so the position is their key
    <span key={i}>
      {i > 0 && (i === kinds.length - 1 ? ' and ' : ', ')}
      {k}
    </span>
  ));

  // part 2: the day's five
  const nextNew = nw ? page.steps.find((s) => s.kind === 'new') : undefined;

  // part 3: the game
  const m = game?.moment;
  const grade = m?.grade ? GRADE_TEXT_MARK[m.grade as ReviewGrade] : null;
  const gameText = m ? (
    <>
      <b>{m.number}</b>
      {grade && <span className="mark">{grade}</span>}
      {m.sentence !== '' ? m.sentence : `Gave up ${m.swing.toFixed(1)} points of win chance.`}
    </>
  ) : null;
  const gameHead = m?.turning_point ? 'See where this game turned' : 'See what you missed';
  const gameOpen = game && m && (
    <Link className="btn" to={game.to}>
      Open move {moveNumber(m.number)}
    </Link>
  );

  return (
    <div className="page fill" id="day">
      <div className="topline">
        <div className="l">
          <strong>{longDate(page.today)}</strong>
        </div>
        <div className="r">
          {page.sites.length > 0 && (
            <span data-tip={accounts}>
              {page.sites.map((s) => `${s.site}${s.newest_game !== null ? `, newest game ${dayText(s.newest_game)}` : ''}`).join(' · ')}
            </span>
          )}
          {imp.button}
          <FetchButton className="btn quiet" />
        </div>
      </div>
      <div className="tstatus">
        <FetchStatus />
        {imp.result}
      </div>
      <div className="quad">
        <section className="sq hero" aria-label="Today">
          <div className="in">
            <h1>{heroTitle}</h1>
            <p>{heroText}</p>
            <div className="foot">
              <div className="row">{heroButtons}</div>
            </div>
          </div>
          <Art piece="wk" />
        </section>

        {due === 0 ? (
          <Tile n={1} name="Repeat" piece="wr" mode="rest" heading="Nothing to repeat today">
            Nothing is due today.
          </Tile>
        ) : (
          <Tile
            n={1}
            name="Repeat"
            piece="wr"
            mode="todo"
            heading={mistakes > 0 ? `Get ${plural(mistakes, 'old mistake', 'old mistakes')} right` : `Repeat ${plural(due, 'opening', 'openings')} you learned`}
            action={
              reviewStep && (
                <Link className="btn" to={reviewStep.to}>
                  {mistakes === 0 && due === 1 ? 'Repeat it' : 'Repeat them'}
                </Link>
              )
            }
          >
            {mistakes > 0 ? <>{kindList} to repeat. Each one you solve waits longer before it comes back.</> : `Play ${due === 1 ? 'it' : 'them'} from memory. The better it goes, the longer it waits before it comes back.`}
          </Tile>
        )}

        {nw === null ? (
          <Tile n={2} name="New puzzles" piece="wn" mode="rest" heading="Nothing new to solve today">
            New puzzles come from a weakness that has five or more of your own puzzles.
          </Tile>
        ) : (
          <Tile
            n={2}
            name="New puzzles"
            piece="wn"
            mode={newDone ? 'done' : 'todo'}
            heading={newDone ? `${WORDS[nw.ids.length] ?? nw.ids.length} puzzles solved` : nw.goal !== '' ? nw.goal : 'New puzzles from your games'}
            dots={
              <div className={`dots${newDone ? ' fin' : ''}`} role="group" aria-label={`${nw.done} of ${nw.ids.length} done`}>
                {nw.ids.map((id, i) => (
                  <Link key={id} to={`/puzzles/${String(id)}`} aria-label={`Puzzle ${i + 1}${i < nw.done ? ' (done)' : ''}`}>
                    <i className={i < nw.done ? 'on' : ''} />
                  </Link>
                ))}
              </div>
            }
            action={
              !newDone &&
              nextNew && (
                <Link className="btn" to={nextNew.to}>
                  {nw.done > 0 ? `Solve the next ${newLeft}` : `Solve ${nw.ids.length} puzzles`}
                </Link>
              )
            }
          >
            {nw.line}
            {nw.line !== '' && '. '}
            {newDone ? 'Wrong ones come back tomorrow.' : `${plural(nw.ids.length, 'position', 'positions')} from your own games.`}
          </Tile>
        )}

        {!gameDone && game && m ? (
          <Tile n={3} name="One game" piece="wb" mode="todo" heading={gameHead} meta={datedLine(m.game_line)} action={gameOpen}>
            {gameText}
          </Tile>
        ) : gameDone && another && game && m ? (
          <Tile n={3} name="One game" piece="wb" mode="done" heading={gameHead} meta={datedLine(m.game_line)} action={gameOpen}>
            {gameText}
          </Tile>
        ) : gameDone ? (
          <Tile
            n={3}
            name="One game"
            piece="wb"
            mode="done"
            heading={looked > 1 ? `${looked} games looked at` : 'Game looked at'}
            action={
              game && (
                <button type="button" className="btn" onClick={() => setAnother(true)}>
                  Show me another
                </button>
              )
            }
          >
            {game ? 'That is enough for today. You can look at another one if you like.' : 'That is enough for today.'}
          </Tile>
        ) : (
          <Tile n={3} name="One game" piece="wb" mode="rest" heading="No game to look at">
            A game comes up when one of your newest ten has a move that gave up a lot, and you have not opened it yet.
          </Tile>
        )}
      </div>
    </div>
  );
}
