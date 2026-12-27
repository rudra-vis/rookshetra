import { type CSSProperties, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { useApi } from '../api/context';
import type { AnswersView, GameMention, LessonRow, LineMoveView, OpeningPage, OpeningTree as Tree, TreeNodeView, VariationView } from '../api/client';
import { START_FEN } from '../board/start';
import { Board } from '../board/Board';
import { Acts, BoardFrame, Deck, Say } from '../look/Deck';
import { Icon } from '../look/icons';
import { MovesLine } from '../look/MovesLine';
import { Art } from '../look/Sprite';
import { Loading, Problem } from './Feedback';
import { learnPath } from './Learn';
import { drillPath } from './OpeningDrill';
import { commonText, lossWords, scoreText, Wdl } from './Openings';
import { moveLabel } from './PlayBoard';
import { useLoad } from './useLoad';
import { dayText, plural } from './words';
import './openings.css';

interface Row {
  node: TreeNodeView;
  depth: number;
  /** The index of the parent row, or -1 for a first move. */
  parent: number;
}

/** Every node in reading order (parents before children), with how deep it is. */
export function flatten(tree: Tree): Row[] {
  const rows: Row[] = [];
  const go = (nodes: TreeNodeView[], depth: number, parent: number) => {
    for (const node of nodes) {
      const at = rows.length;
      rows.push({ node, depth, parent });
      go(node.children, depth + 1, at);
    }
  };
  go(tree.children, 0, -1);
  return rows;
}

/**
 * The row of the book move after which most of his games go out of the book: the games that
 * continue with a move the book does not name. `-1` when no game leaves the book there (Step 10q).
 */
export function leavesBook(rows: Row[]): { at: number; games: number } {
  let best = { at: -1, games: 0 };
  rows.forEach((r, i) => {
    if (!r.node.book) {
      return;
    }
    const games = r.node.children.filter((c) => !c.book).reduce((sum, c) => sum + c.games, 0);
    if (games > best.games) {
      best = { at: i, games };
    }
  });
  return best;
}

/** "1.e4" for White's move, "1...d5" for Black's. */
export function moveText(node: TreeNodeView): string {
  const n = Math.floor(node.ply / 2) + 1;
  return node.mover === 'white' ? `${String(n)}.${node.san}` : `${String(n)}...${node.san}`;
}

/** "1. e4 e5 2. Nf3": a line in the words players write it. */
function lineWords(line: LineMoveView[]): string {
  return line.map((m, i) => `${i % 2 === 0 ? `${String(i / 2 + 1)}. ` : ''}${m.san}`).join(' ');
}

/** The engine's word for the end of a line, from the user's side. */
function worthName(word: string, theirSlip: boolean): string {
  return word === 'good' ? (theirSlip ? 'Their mistake' : 'Good for you') : word === 'bad' ? 'Avoid' : 'Fair';
}

/**
 * A score in pawns from the user's side: "+0.8". The number is cut, not rounded, so it never says the
 * other side of the 0.7 border than the word.
 */
function pawnsText(cp: number): string {
  if (Math.abs(cp) >= 1500) {
    return 'mate';
  }
  const pawns = (Math.floor(Math.abs(cp) / 10) / 10).toFixed(1);
  return `${pawns === '0.0' ? '' : cp > 0 ? '+' : '−'}${pawns}`;
}

/** The word with its score: "Avoid −1.2" (Steps 10bk, 10br). */
export function worthText(word: string, theirSlip: boolean, cp: number | null): string {
  const name = worthName(word, theirSlip);
  if (cp === null) {
    return name;
  }
  const pawns = pawnsText(cp);
  return pawns === 'mate' ? `${name}, mate` : `${name} ${pawns}`;
}

/** What each word means, in the words of the page (Step 10br). */
const WORDS: [string, string, string][] = [
  ['Fair', 'about level at the end of the line', 'Neither side is ahead at the end'],
  ['Good for you', 'you end up ahead, by 0.7 of a pawn or more', 'You end up ahead'],
  ['Their mistake', 'you end up ahead, because they slip on the way', 'You end up ahead, because they slip on the way'],
  ['Avoid', 'you end up behind', 'You end up behind'],
];

/** "**Fair.** Neither side is ahead at the end (+0.3)." */
function WorthLine({ word, theirSlip, cp }: { word: string; theirSlip: boolean; cp: number | null }) {
  const name = worthName(word, theirSlip);
  const text = WORDS.find(([w]) => w === name)?.[2] ?? '';
  return (
    <span data-testid="worth">
      <b>{name}.</b> {text}
      {cp !== null && ` (${pawnsText(cp)})`}.
    </span>
  );
}

/** The word with its score, marked: the one number on this page that stands in plain view (Step 10bk). */
function Worth({ word, theirSlip, cp }: { word: string; theirSlip: boolean; cp: number | null }) {
  return <span data-testid="worth">{worthText(word, theirSlip, cp)}</span>;
}

/** What the tree says about the position after the first `at` moves of `moves`: the move reached and what follows. */
function nodeAt(tree: Tree, moves: LineMoveView[], at: number): { node: TreeNodeView | null; children: TreeNodeView[] } | null {
  let children = tree.children;
  let node: TreeNodeView | null = null;
  for (let i = 0; i < at; i += 1) {
    const next = children.find((c) => c.uci === moves[i]?.uci);
    if (!next) {
      return null;
    }
    node = next;
    children = next.children;
  }
  return { node, children };
}

/** His best or worst game, as a button-sized link to its review. */
function Mention({ best, game }: { best: boolean; game: GameMention }) {
  const result = game.result ?? 'not finished';
  return (
    <Link to={`/games/${String(game.game_id)}`} title={dayText(game.played_at)}>
      <span className={best ? 'up1' : 'down1'} style={{ gridRow: '1 / 3' }}>
        <Icon name={best ? 'up' : 'drop'} />
      </span>
      <b>
        {best ? 'Best' : 'Worst'}: {result}
      </b>
      <span>
        {String(Math.round(game.accuracy))}%, {game.opponent}
      </span>
    </Link>
  );
}

/** What players answer to the opening, each with its share and the user's best reply (Step 10br). */
function AnswerList({ answers, to }: { answers: AnswersView; to: string }) {
  return (
    <section aria-label="What players answer">
      <h3>
        What players{answers.who === 'under1000' ? ' under 1000' : ''} answer to {to}
      </h3>
      {answers.rows.map((r) => (
        <div key={r.san} className="an1">
          <b>{r.san}</b>
          <i aria-hidden="true" style={{ '--w': `${String(r.of_100)}%` } as CSSProperties} />
          <span>
            {r.of_100} of 100
            {r.reply !== null && (
              <>
                {' '}
                · you play <b>{r.reply}</b>
              </>
            )}
          </span>
        </div>
      ))}
    </section>
  );
}

interface Props {
  page: OpeningPage;
  tree: Tree;
  lessons: LessonRow[];
  variation: string | null;
}

function OpeningPageView({ page, tree, lessons, variation }: Props) {
  const navigate = useNavigate();
  const side = page.side === 'black' ? 'black' : 'white';
  const sideName = side === 'white' ? 'White' : 'Black';
  const others = side === 'white' ? 'Black' : 'White';
  const rows = useMemo(() => flatten(tree), [tree]);
  const leaving = useMemo(() => leavesBook(rows), [rows]);
  const leavingNode = leaving.at >= 0 ? (rows[leaving.at]?.node ?? null) : null;
  const picked = variation === null ? null : ([...page.variations, ...page.never].find((v) => v.name === variation) ?? null);
  const [v, setV] = useState<VariationView | null>(picked);
  const [moves, setMoves] = useState<LineMoveView[]>((picked ?? page).line);
  const [at, setAt] = useState((picked ?? page).line.length);
  const [tab, setTab] = useState<'vars' | 'moves'>('vars');

  // the arrow keys, Home and End step the line, as on a review
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) {
        return;
      }
      if (e.altKey || e.ctrlKey || e.metaKey) {
        return;
      }
      if (e.key === 'ArrowRight') {
        setAt((n) => Math.min(moves.length, n + 1));
      } else if (e.key === 'ArrowLeft') {
        setAt((n) => Math.max(0, n - 1));
      } else if (e.key === 'Home') {
        setAt(0);
      } else if (e.key === 'End') {
        setAt(moves.length);
      } else {
        return;
      }
      e.preventDefault();
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [moves.length]);

  const subject = v ?? page;
  const played = subject.games > 0;
  const current = at === 0 ? null : (moves[at - 1] ?? null);
  const fen = current?.fen ?? START_FEN;
  const here = tab === 'moves' ? nodeAt(tree, moves, at) : null;
  // the games through the position on the board when his games went there, else all of the opening's
  const through = nodeAt(tree, moves, at);
  const shown = through?.node ?? null;
  const showCount = shown?.games ?? tree.games;
  const showSearch = shown?.search ?? tree.search;

  const choose = (row: VariationView | null) => {
    const next = row === v ? null : row;
    setV(next);
    const line = (next ?? page).line;
    setMoves(line);
    setAt(line.length);
  };
  const play = (node: TreeNodeView) => {
    setMoves([...moves.slice(0, at), { san: node.san, uci: node.uci, fen: node.fen, says: node.says }]);
    setAt(at + 1);
    setV(null);
  };

  const wins = subject.wins;
  const score = subject.score;
  const lineOfSubject = subject.line;
  const lesson = lessons.find((l) => l.side === side && l.family === page.family && l.variation === (v?.name ?? null));
  // only the opening itself was counted, not its variations
  const often = v ? '' : page.one_in === null ? ' · very rare' : ` · about ${commonText(page.one_in)} games ${page.at_level ? 'at your level' : 'by players under 1000'}`;
  // the user's own move after an opening that the other side chose, and then the move to answer
  const reply = page.reply;
  const answered = reply ?? page.line.at(-1);
  const answeredAt = page.line.length + (reply ? 1 : 0);
  const facts = v === null && (
    <>
      {reply && (
        <>
          <dt>Answer</dt>
          <dd>
            Play <b>{moveLabel(answeredAt, reply.san)}</b>. It {reply.says}
          </dd>
        </>
      )}
      {page.idea && (
        <>
          <dt>Idea</dt>
          <dd>
            {page.idea.text}{' '}
            <a className="from1" href={page.idea.url} aria-label="From Wikibooks: open its page on this opening">
              From Wikibooks
            </a>
          </dd>
        </>
      )}
    </>
  );
  const learned = lesson && (
    <p className="learned1">{lesson.due ? 'You learned it, and it is back today: play it from memory.' : `You learned it. It comes back on ${dayText(lesson.due_on)}.`}</p>
  );
  /** The card at the top: how he scores, or how and when to play a line he never has. */
  function card() {
    if (!played) {
      const k = lineOfSubject.length - 1;
      const last = lineOfSubject[k];
      const mine = k % 2 === 0 === (side === 'white');
      const before = lineOfSubject.slice(0, k);
      return {
        k: `New to you${often}`,
        h: v ? v.name : page.family,
        body:
          last === undefined ? (
            <p>The book has no line for this name.</p>
          ) : (
            <>
              <dl className="how1">
                <dt>When</dt>
                <dd>
                  {before.length > 0 ? `After ${lineWords(before)}.` : 'From the first move.'} {mine ? 'You choose it.' : `${others} chooses it.`}
                </dd>
                <dt>How</dt>
                <dd>
                  {mine ? 'Play' : 'Expect'} <b>{moveLabel(k + 1, last.san)}</b>. It {last.says}
                </dd>
                {facts}
                {subject.word !== null && (
                  <>
                    <dt>Worth</dt>
                    <dd>
                      <WorthLine word={subject.word} theirSlip={subject.their_slip} cp={subject.cp} />
                    </dd>
                  </>
                )}
              </dl>
              {learned}
            </>
          ),
      };
    }
    const percent = score === null ? null : Math.round(score * 100);
    const once = subject.games === 1;
    const result = wins > 0 ? 'won' : subject.draws > 0 ? 'drawn' : subject.losses > 0 ? 'lost' : null;
    return {
      k: `${plural(subject.games, 'game', 'games')} as ${sideName}${often}`,
      h: v ? v.name : percent === null ? 'No finished game' : `You score ${String(percent)}%`,
      body: (
        <>
          <Wdl wins={subject.wins} draws={subject.draws} losses={subject.losses} />
          <p>
            {v && subject.games > 1 && percent !== null ? `You score ${String(percent)}%: ` : ''}
            {once ? (result === null ? 'Played once, not finished.' : `Played once, ${result}.`) : `${String(subject.wins)} won, ${String(subject.draws)} drawn, ${String(subject.losses)} lost.`}
            {once && subject.word !== null && (
              <>
                {' '}
                The engine’s word on the end of this line: <Worth word={subject.word} theirSlip={subject.their_slip} cp={subject.cp} />.
              </>
            )}
            {!v && (
              <>
                {' '}
                <span data-tip="How much your first ten moves give away">Early slips: {lossWords(page.avg_loss).toLowerCase()}.</span>
              </>
            )}
          </p>
          {subject.best && subject.worst && (
            <div className="bw">
              <Mention best game={subject.best} />
              <Mention best={false} game={subject.worst} />
            </div>
          )}
          {v === null && (reply !== null || page.idea !== null) && <dl className="how1">{facts}</dl>}
          {learned}
        </>
      ),
    };
  }
  const c = card();

  const variations = page.variations.length + page.never.length;
  const slip = tab === 'moves' ? here?.children.find((n) => n.slip) : undefined;
  const name = v ? `${page.family}: ${v.name}` : page.family;
  const practise = () => {
    const id = lineOfSubject.map((m) => m.uci).join(' ');
    void navigate(`/play?line=${encodeURIComponent(id)}&name=${encodeURIComponent(name)}&color=${side}`);
  };

  const variationRow = (row: VariationView) => (
    <button key={row.name} type="button" className="vr" aria-pressed={v === row} onClick={() => choose(row)}>
      <b>{row.name}</b>
      {row.games > 0 ? <span className="ct">{plural(row.games, 'game', 'games')}</span> : <span />}
      <small>{lineWords(row.line)}</small>
      {row.games > 0 ? <Wdl wins={row.wins} draws={row.draws} losses={row.losses} /> : <span className="ct">{row.word === null ? '' : <Worth word={row.word} theirSlip={row.their_slip} cp={row.cp} />}</span>}
    </button>
  );

  return (
    <BoardFrame
      className="opening-page"
      bar={false}
      top={
        <div className="who">
          <Link className="ic back1" to="/openings" aria-label="Back to all openings" title="All openings">
            <Icon name="left" />
          </Link>
          <b>{page.family}</b>
          <span className="chip1">As {sideName}</span>
        </div>
      }
      board={
        <div className="bbd">
          <Board
            fen={fen}
            orientation={side}
            label={current ? `Position after ${moveLabel(at, current.san)}` : 'The starting position'}
            lastMove={current ? { from: current.uci.slice(0, 2), to: current.uci.slice(2, 4) } : null}
            lastArrow={current ? { from: current.uci.slice(0, 2), to: current.uci.slice(2, 4) } : null}
          />
        </div>
      }
      bottom={
        <div className="who does" aria-live="polite">
          {current ? (
            <>
              <b>{moveLabel(at, current.san)}</b>
              <span>{current.says}</span>
            </>
          ) : (
            <>
              <b>The start</b>
              <span>Press the arrows to play the moves.</span>
            </>
          )}
        </div>
      }
      deck={
        <Deck label="The opening">
          <Say label="This opening" stage="ostage">
            <div className="k-top">
              {c.k}
              <span className="k-gap" />
            </div>
            <h2>{c.h}</h2>
            {c.body}
            <div className="room">
              <Art piece={side === 'white' ? 'wb' : 'bb'} />
            </div>
          </Say>
          <MovesLine moves={moves.map((m, i) => ({ san: m.san, label: moveLabel(i + 1, m.san) }))} at={at} onAt={setAt} list={false} empty="The start" />
          <div className="olist">
            {page.games > 0 && (
              <div className="pair" role="group" aria-label="What the list shows">
                <button type="button" aria-pressed={tab === 'vars'} onClick={() => setTab('vars')}>
                  Variations
                </button>
                <button type="button" aria-pressed={tab === 'moves'} onClick={() => setTab('moves')}>
                  Your moves
                </button>
              </div>
            )}
            <div className="oscroll" role="region" aria-label={tab === 'vars' || page.games === 0 ? 'Variations' : 'Your moves'}>
              {tab === 'moves' && page.games > 0 && slip?.slip && (
                <div className="drill1">
                  <span>
                    <b>{moveLabel(at + 1, slip.san)}</b> is a slip, {slip.slip.games} of {slip.slip.of} times.
                  </span>
                  <Link className="btn" to={drillPath(slip.slip.drill)}>
                    Drill this line
                  </Link>
                </div>
              )}
              {tab === 'moves' && page.games > 0 && leavingNode !== null && here?.node === leavingNode && (
                <p className="leaves">
                  Here most of your games leave the book: {leaving.games} of {leavingNode.games} go on with a move it does not name.
                </p>
              )}
              {tab === 'vars' || page.games === 0 ? (
                <>
                  {page.answers && answered && <AnswerList answers={page.answers} to={moveLabel(answeredAt, answered.san)} />}
                  {variations > 0 ? (
                    <>
                      <h3>{variations === 1 ? 'Its one variation' : `All ${String(variations)} variations`}</h3>
                      <dl className="key1" aria-label="What the words mean">
                        {WORDS.map(([word, text]) => (
                          <div key={word}>
                            <dt>{word}</dt>
                            <dd>{text}</dd>
                          </div>
                        ))}
                      </dl>
                      {page.variations.map(variationRow)}
                      {page.variations.length > 0 && page.never.length > 0 && <h3>New to you</h3>}
                      {page.never.map(variationRow)}
                    </>
                  ) : (
                    <p className="note1">The book has no variations of this opening.</p>
                  )}
                </>
              ) : here === null ? (
                <p className="note1">None of your games had this position.</p>
              ) : here.children.length > 0 ? (
                <>
                  <h3>{(at % 2 === 0) === (side === 'white') ? 'You played here' : 'They played here'}</h3>
                  {here.children.map((m) => (
                    <button key={m.uci} type="button" className="vr" onClick={() => play(m)}>
                      <b>
                        {moveLabel(at + 1, m.san)}
                        {m.book && <span className="t2">Book</span>}
                        {!m.book && (here.node === null || here.node.book) && <span className="t2">Leaves the book</span>}
                        {m.slip && <span className="t2 bad1">Slip {m.slip.games} of {m.slip.of}</span>}
                      </b>
                      <span className="ct">{plural(m.games, 'game', 'games')}</span>
                      <small>you score {scoreText(m.score)}</small>
                      <Wdl wins={m.wins} draws={m.draws} losses={m.losses} />
                    </button>
                  ))}
                </>
              ) : (
                <p className="note1">{here.node && here.node.games > 1 ? 'Your games are not followed past move 10.' : 'Only one game went further.'}</p>
              )}
            </div>
          </div>
          <Acts label="This opening">
            {lineOfSubject.length > 0 && (
              <Link className="act main" to={learnPath(`${side}:${name}`)}>
                {lesson === undefined ? 'Learn it' : lesson.due ? 'Play it from memory' : 'Learn it again'}
              </Link>
            )}
            <button type="button" className="act" disabled={lineOfSubject.length === 0} onClick={practise}>
              Play it against a bot
            </button>
            {tree.games > 0 && (
              <Link className="act" to={`/games?q=${encodeURIComponent(showSearch)}`}>
                {showCount === 1 ? 'Show the game' : `Show the ${String(showCount)} games`}
              </Link>
            )}
          </Acts>
        </Deck>
      }
    />
  );
}

/** One opening with one colour (Step 10ax): the board plays its line, its variations beside it. */
export function OpeningTreeScreen() {
  const { family = '' } = useParams();
  const [params] = useSearchParams();
  const side = params.get('side') === 'black' ? 'black' : 'white';
  const variation = params.get('variation');
  // one route element serves every opening, so each change of address starts a new screen that reads
  // its own page (B-191, as B-180 for the puzzle hub)
  return <PageLoader key={`${side}|${family}|${variation ?? ''}`} family={family} side={side} variation={variation} />;
}

function PageLoader({ family, side, variation }: { family: string; side: 'white' | 'black'; variation: string | null }) {
  const api = useApi();
  const [state, reload] = useLoad(async () => {
    const [page, tree, lessons] = await Promise.all([api.openingPage(family, side), api.openingTree(family, side), api.lessons()]);
    return { page, tree, lessons };
  });
  if (state.status === 'loading') {
    return (
      <div className="page">
        <Loading what="this opening" />
      </div>
    );
  }
  if (state.status === 'error') {
    return (
      <div className="page">
        <Problem error={state.error} onRetry={reload} />
        <p>
          <Link to="/openings">Back to your openings</Link>
        </p>
      </div>
    );
  }
  return <OpeningPageView page={state.data.page} tree={state.data.tree} lessons={state.data.lessons} variation={variation} />;
}
