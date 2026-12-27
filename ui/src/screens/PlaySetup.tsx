import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import { MiniBoard } from '../board/miniBoard';
import { type ApiClient, type ApiError, type BookLineView, type DrillStart, type HumanStatus, type OpponentRecordView, type OwnOpeningView, type PlayState, type PlaySuggestion, toFailure } from '../api/client';
import { Icon } from '../look/icons';
import { Pick, Pop, Switch } from '../look/Pop';
import { Art } from '../look/Sprite';
import { Tour, type TourStep } from '../look/Tour';
import { AssistRow, HELP_TILES, helpersOfLevel, levelOf } from './assist';
import { MAIN_CONTROLS, MORE_CONTROLS, controlName, speedOf } from './clocks';
import { Drills } from './Drills';
import { HUMAN_ENGINES } from './engines';
import { Problem } from './Feedback';
import { gameDay } from './words';

type Color = 'white' | 'black' | 'random';

/** What the setup page hands to `playNew`. */
export interface NewStart {
  fen: string | null;
  color: Color;
  level: number;
  assist: string;
  custom: string[];
  clock: string;
  book_line: string | null;
  /** The engine's pace, only when he switched it; the backend decides otherwise (on with a clock). */
  pace?: boolean;
}

type Opponent = 'easy' | 'mid' | 'best' | 'stockfish';

const OPPONENTS: { id: Opponent; name: string; piece: string; level: number | null; kind: string }[] = [
  { id: 'easy', name: 'Easy', piece: 'wp', level: 17, kind: 'weaker' },
  { id: 'mid', name: 'Mid', piece: 'wn', level: 18, kind: 'middle' },
  { id: 'best', name: 'Best', piece: 'wq', level: 19, kind: 'stronger' },
  { id: 'stockfish', name: 'Stockfish', piece: 'wk', level: null, kind: '' },
];

/** Which opponent plays a level: 17 to 19 are Easy, Mid and Best, 9 to 16 are Stockfish's eight. */
function opponentOf(level: number): Opponent {
  return level === 17 ? 'easy' : level === 18 ? 'mid' : level === 19 ? 'best' : 'stockfish';
}

/** "No clock", "10 min", "30 min", "3+2". */
export function timeName(control: string): string {
  return control === 'unlimited' ? 'No clock' : controlName(control, true);
}

/** Your score against one opponent: only the counts above 0, then the last game, or "Not played yet". */
function Score({ record }: { record: OpponentRecordView | undefined }) {
  if (record === undefined || record.won + record.drawn + record.lost === 0 || record.last === null) {
    return <p className="rec">Not played yet</p>;
  }
  const counts: [number, string, string][] = [
    [record.won, 'won', 'w'],
    [record.drawn, 'drawn', 'd'],
    [record.lost, 'lost', 'l'],
  ];
  const { last } = record;
  const how = last.outcome === 'drawn' ? 'a draw' : last.outcome;
  const at = record.opponent === 'stockfish' ? ` at ${last.label.replace('Stockfish ', '')}` : '';
  return (
    <>
      <p className="rec">
        {counts
          .filter(([n]) => n > 0)
          .map(([n, word, colour]) => (
            <span key={word}>
              <i className={colour} aria-hidden="true" />
              <b>{n}</b> {word}
            </span>
          ))}
      </p>
      <p className="rec2">{`Last: ${how}${at} · ${gameDay(last.played_at)}`}</p>
    </>
  );
}

/** Polls while a Remake runs, once a second, and tells the screen how far it is; the screen reads again when it is over. */
function useRemakeProgress(api: ApiClient, human: HumanStatus, onStatus: (status: HumanStatus) => void, onRemade: () => void, onFailure: (e: ApiError) => void) {
  const running = human.remake.state === 'running';
  useEffect(() => {
    if (!running) {
      return undefined;
    }
    const timer = window.setInterval(() => {
      api
        .humanStatus()
        .then((status) => {
          onStatus(status);
          if (status.remake.state !== 'running') {
            onRemade();
          }
        })
        .catch((thrown: unknown) => onFailure(toFailure(thrown).error));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [api, running, onStatus, onRemade, onFailure]);
}

/** In the bot window: the two bots as two cards, each with what it is like, whom it suits and whose games it learned from (Step 10bp). */
function BotCards({ engine, own, onEngine }: { engine: string; own: boolean; onEngine: (engine: string) => void }) {
  return (
    <>
      <div className="kinds" role="radiogroup" aria-label="How it plays">
        {HUMAN_ENGINES.map((e) => (
          <button key={e.id} type="button" className="kind" role="radio" aria-checked={engine === e.id} onClick={() => onEngine(e.id)}>
            <b>{e.label}</b>
            <span>{e.about}</span>
            <strong>{e.suits}</strong>
            <small>
              Learned from {own ? 'your opponents' : 'the games in the app'}
              {e.lichess && ' and Lichess players'}
            </small>
            <svg className="i" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12.500l4.500 4.500L19 7.500" />
            </svg>
          </button>
        ))}
      </div>
      <p>Try both and keep the one that suits you.</p>
    </>
  );
}

/** In the bot window: a line for each speed's bot, with Make it or Make again; one is made at a time, and its progress takes the place of its button (Steps 10aj, 10as, 10bh). */
function BotLines({ api, human, onStatus, failure, onFailure }: { api: ApiClient; human: HumanStatus; onStatus: (status: HumanStatus) => void; failure: ApiError | null; onFailure: (e: ApiError | null) => void }) {
  const { remake } = human;
  const running = remake.state === 'running';
  // the engine kept from before the bots by speed has one profile, told in its note
  const lines = human.bots.length > 0 ? human.bots : [{ speed: 'mixed', name: 'All speeds', ready: human.own, text: human.note, instead: null, button: human.can_remake ? 'Remake' : null }];
  const make = (speed: string) => {
    onFailure(null);
    api
      .humanRemake(speed)
      .then(() => api.humanStatus())
      .then(onStatus)
      .catch((thrown: unknown) => onFailure(toFailure(thrown).error));
  };
  return (
    <>
      <h3>One bot for each speed, made from your last {human.needed} games of it</h3>
      <ul className="bots" aria-label="Your bots">
        {lines.map((l) => (
          <li key={l.speed} data-speed={l.speed}>
            <i className={l.ready ? 'yes' : 'no'} role="img" aria-label={l.ready ? 'Made' : 'Not made'} />
            <b>{l.name}</b>
            <p>
              {l.text}
              {l.instead !== null && <span>{l.instead}</span>}
            </p>
            {running && remake.speed === l.speed ? (
              <p role="status">
                <progress aria-label="Progress" value={remake.done} max={Math.max(remake.total, 1)} /> {remake.total === 0 ? 'Reading your games' : `${String(remake.done)} of ${String(remake.total)} positions`}
              </p>
            ) : (
              l.button !== null && (
                <button type="button" className="btn quiet" disabled={running} aria-label={`${l.button}: ${l.name}`} onClick={() => make(l.speed)}>
                  {l.button}
                </button>
              )
            )}
          </li>
        ))}
      </ul>
      {human.bots.length > 0 && human.note !== '' && <p data-testid="profile-note">{human.note}</p>}
      {!running && remake.message !== null && (
        <p role="status" className={remake.state === 'failed' ? 'problem' : undefined}>
          {remake.message}
        </p>
      )}
      {failure && <Problem error={failure} />}
    </>
  );
}

/** "As White, 12 games". */
function ownAbout(o: OwnOpeningView): string {
  return `As ${o.color === 'white' ? 'White' : 'Black'}, ${String(o.games)} game${o.games === 1 ? '' : 's'}`;
}

/** "1. e4 c6 2. d4" from the line's moves in SAN. */
export function lineMoves(moves: string[]): string {
  return moves.map((san, i) => (i % 2 === 0 ? `${String(i / 2 + 1)}. ${san}` : san)).join(' ');
}

/** The Opening window: any, one he plays often, or one found in the book. A press on the one picked unticks it (Steps 10ae, 10ax). */
function OpeningWindow({ chosen, onChoose }: { chosen: { id: string; name: string } | null; onChoose: (line: { id: string; name: string } | null, color?: 'white' | 'black') => void }) {
  const api = useApi();
  const [text, setText] = useState('');
  const [found, setFound] = useState<{ text: string; lines: BookLineView[] } | null>(null);
  const [own, setOwn] = useState<OwnOpeningView[]>([]);
  useEffect(() => {
    let current = true;
    api
      .bookOpenings()
      .then((openings) => current && setOwn(openings))
      // without them the search still works
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [api]);
  useEffect(() => {
    if (text.trim() === '') {
      return undefined;
    }
    let current = true;
    api
      .bookLines(text)
      .then((lines) => current && setFound({ text, lines }))
      .catch(() => current && setFound({ text, lines: [] }));
    return () => {
      current = false;
    };
  }, [api, text]);
  const lines = text.trim() !== '' && found?.text === text ? found.lines : null;
  const stands = (id: string) => chosen?.id === id;
  return (
    <>
      <Pick on={chosen === null} name="Any opening" about="Play what you like." onPick={() => onChoose(null)} />
      {own.length > 0 && <hr />}
      {own.length > 0 && <h3>Practise one you play often</h3>}
      {own.map((o) => (
        <Pick key={`${o.color}:${o.line}`} on={stands(o.line)} name={o.name} about={ownAbout(o)} onPick={() => (stands(o.line) ? onChoose(null) : onChoose({ id: o.line, name: o.name }, o.color === 'black' ? 'black' : 'white'))} />
      ))}
      <hr />
      <h3>Or find one in the book</h3>
      <input type="search" placeholder="Caro-Kann" aria-label="Search the book" value={text} onChange={(e) => setText(e.target.value)} />
      {lines !== null && lines.length === 0 && <p>No line of the book has those words.</p>}
      {/* names repeat ("Caro-Kann Defense" names seven lines): each row is its own line, by id */}
      {lines?.map((l) => (
        <Pick key={l.id} id={l.id} on={stands(l.id)} name={`${l.name} ${l.eco}`} about={lineMoves(l.moves)} onPick={() => (stands(l.id) ? onChoose(null) : onChoose({ id: l.id, name: l.name }))} />
      ))}
      {chosen !== null && lines === null && !own.some((o) => o.line === chosen.id) && <Pick on name={chosen.name} onPick={() => onChoose(null)} />}
      <p>The engine answers with book moves, the ones you meet most. The game then starts from move 1.</p>
    </>
  );
}

/** The Time window: the main controls, the rest, a custom one, and the engine's pace (Steps 10ad, 10ax). */
function TimeWindow({ clock, onPick, bot, paced, onPace }: { clock: string; onPick: (control: string) => void; bot: boolean; paced: boolean; onPace: () => void }) {
  const listed = [...MAIN_CONTROLS, ...MORE_CONTROLS.flatMap((g) => [...g.controls])] as string[];
  const custom = !listed.includes(clock);
  const [minutes, setMinutes] = useState(custom ? Number(clock.split('+')[0]) / 60 : 15);
  const [increment, setIncrement] = useState(custom ? Number(clock.split('+')[1]) : 0);
  const one = (control: string, big?: string) => (
    <button key={control} type="button" className="t1" aria-pressed={clock === control} onClick={() => onPick(control)}>
      {big ?? timeName(control)}
    </button>
  );
  return (
    <>
      <div className="big3">{MAIN_CONTROLS.map((c) => one(c, timeName(c)))}</div>
      <div className="times">
        {MORE_CONTROLS.map((group) => (
          <TimeGroup key={group.name} name={group.name}>
            {group.controls.filter((c) => !(MAIN_CONTROLS as readonly string[]).includes(c)).map((c) => one(c))}
          </TimeGroup>
        ))}
        <span>Your own</span>
        <div style={{ alignItems: 'center' }}>
          <input type="number" min={1} max={180} value={Number.isNaN(minutes) ? '' : minutes} aria-label="Minutes" onChange={(e) => setMinutes(e.target.valueAsNumber)} /> min +
          <input type="number" min={0} max={60} value={Number.isNaN(increment) ? '' : increment} aria-label="Seconds a move" onChange={(e) => setIncrement(e.target.valueAsNumber)} /> s
          <button
            type="button"
            className="t1"
            aria-pressed={custom}
            onClick={() => {
              const m = Math.max(1, Math.min(180, Number.isNaN(minutes) ? 15 : minutes));
              const s = Math.max(0, Math.min(60, Number.isNaN(increment) ? 0 : increment));
              onPick(`${String(Math.round(m * 60))}+${String(s)}`);
            }}
          >
            Use
          </button>
        </div>
      </div>
      <p>3+2 is 3 minutes each, plus 2 seconds after every move.</p>
      {bot && (
        <>
          <hr />
          <Switch on={paced} name="The engine takes its time" about="It waits as long as a person would. Off: it answers at once." onToggle={onPace} />
        </>
      )}
    </>
  );
}

function TimeGroup({ name, children }: { name: string; children: ReactNode }) {
  return (
    <>
      <span>{name}</span>
      <div role="group" aria-label={name}>
        {children}
      </div>
    </>
  );
}

/** A game was held when he pressed Play from here (Step 10aw): he says what happens to it. It takes the place of the four opponents. */
export function HeldGame({ game, onBack, onSave, onDiscard, error }: { game: PlayState; onBack: () => void; onSave: () => void; onDiscard: () => void; error: ApiError | null }) {
  const over = game.ended !== null;
  const move = game.fen.split(' ')[5] ?? '1';
  return (
    <section aria-label="Your game in progress" className="held">
      <h2>{over ? 'Your game is finished and not saved yet' : 'You have a game in progress'}</h2>
      <p>
        {over ? `Your game at ${game.level_label} is finished and not saved yet.` : `You have a game in progress: ${game.level_label}, move ${move}.`} {over ? 'Save it or discard it first.' : 'Only one game can be in progress.'}
      </p>
      <div className="row">
        {over ? (
          <>
            <button type="button" className="btn" onClick={onSave}>
              Save it
            </button>
            <button type="button" className="btn alt" onClick={onDiscard}>
              Discard it
            </button>
          </>
        ) : (
          <>
            <button type="button" className="btn" onClick={onBack}>
              Go back to it
            </button>
            <button type="button" className="btn alt" onClick={onDiscard}>
              Discard it and play from here
            </button>
          </>
        )}
      </div>
      {error && <Problem error={error} />}
    </section>
  );
}

interface Props {
  suggestion: PlaySuggestion;
  human: HumanStatus;
  onStatus: (status: HumanStatus) => void;
  onRemade: () => void;
  /** Play from here: the position, the side, and the game and move it came from (Review's address). */
  from: { fen: string; side: Color; game: number | null; ply: number | null } | null;
  /** An opening picked on its page ("Play it against a bot", Steps 10ax and 10br): the game starts from this book line. */
  openLine?: { id: string; name: string; side: Color } | null;
  /** A game that was held when he arrived with a position. */
  held: { game: PlayState; onBack: () => void; onSave: () => void; onDiscard: () => void; error: ApiError | null } | null;
  onStart: (start: NewStart) => void;
  error: ApiError | null;
  /** The saved choice of which bot plays Easy, Mid and Best. */
  engine: string;
  onEngine: (engine: string) => void;
  /** True while a choice is being saved: a game starts only with it. */
  engineBusy: boolean;
  engineError: ApiError | null;
  /** The id of the game just saved, for the note under the title. */
  savedId: number | null;
  onDrill: (start: DrillStart) => void;
}

/** The page before a game (Step 10ax): four opponents, one picked, and everything else about the game in one block. */
export function PlaySetup({ suggestion, human, onStatus, onRemade, from, openLine = null, held, onStart, error, engine, onEngine, engineBusy, engineError, savedId, onDrill }: Props) {
  const api = useApi();
  const stockfish = suggestion.levels.filter((l) => l.level >= 9 && l.level <= 16);
  const [foe, setFoe] = useState<Opponent>(opponentOf(suggestion.level));
  const [rating, setRating] = useState(() => Math.max(0, stockfish.findIndex((l) => l.level === suggestion.level)));
  const [color, setColor] = useState<Color>(from?.side ?? openLine?.side ?? 'random');
  // the level used last, Full the first time (Step 10af)
  const [assist, setAssist] = useState(suggestion.assist);
  const [custom, setCustom] = useState(suggestion.custom);
  // the time control used last, 30 minutes the first time (Step 10ad)
  const [clock, setClock] = useState(suggestion.clock);
  const [pace, setPace] = useState<boolean | null>(null);
  const [line, setLine] = useState<{ id: string; name: string } | null>(openLine === null ? null : { id: openLine.id, name: openLine.name });
  const [popFor, setPopFor] = useState<'time' | 'line' | 'bot' | null>(null);
  const [how, setHow] = useState(false);
  const [remakeFailure, setRemakeFailure] = useState<ApiError | null>(null);
  const timeButton = useRef<HTMLButtonElement>(null);
  const lineButton = useRef<HTMLButtonElement>(null);
  const botButton = useRef<HTMLButtonElement>(null);
  const closePop = useCallback(() => setPopFor(null), []);
  useRemakeProgress(api, human, onStatus, onRemade, setRemakeFailure);

  const own = human.own;
  const bot = foe !== 'stockfish';
  const paced = pace ?? clock !== 'unlimited';
  const on = helpersOfLevel(assist, custom);
  const level = foe === 'stockfish' ? (stockfish[rating]?.level ?? 9) : (OPPONENTS.find((o) => o.id === foe)?.level ?? 18);
  const next = suggestion.next_after_wins;
  // who plays the picked clock, and why when it is not that speed's own bot (Step 10bh)
  const plays = bot ? human.plays.find((p) => p.speed === speedOf(clock))?.text : undefined;
  const botName = HUMAN_ENGINES.find((e) => e.id === engine)?.label ?? HUMAN_ENGINES[0].label;
  const toggle = (which: 'time' | 'line' | 'bot') => setPopFor((now) => (now === which ? null : which));
  const pick = (id: Opponent) => {
    setFoe(id);
    setPopFor(null);
  };
  const fromMove = from === null ? null : Math.floor((from.ply ?? 0) / 2) + 1;
  const fromWhite = from?.fen.split(' ')[1] !== 'b';

  const steps: TourStep[] = [
    {
      h: 'Easy, Mid and Best',
      p: 'They play like the people in your last 100 analysed games, mistakes included.',
      pic: (
        <div className="row3">
          {['wp', 'wn', 'wq'].map((p) => (
            <Art key={p} piece={p} className="" />
          ))}
        </div>
      ),
      at: '.foes',
    },
    {
      h: 'Natural or Unpredictable',
      p: 'They play alike until the bot is far ahead: then Natural wins more often. Natural is best if you are rated 800 or more, Unpredictable if under. Try both: the small button on your opponent switches. Each was far ahead 192 times in test games.',
      pic: (
        <table className="versus">
          <thead>
            <tr>
              <td />
              <th scope="col">Natural</th>
              <th scope="col">Unpredictable</th>
              <th scope="col">People</th>
            </tr>
          </thead>
          <tbody>
            {[
              ['Wins when far ahead', '57%', '46%', '69%'],
              ['Draws when far ahead', '29%', '45%', '3%'],
            ].map(([what, ...cells]) => (
              <tr key={what}>
                <th scope="row">{what}</th>
                {cells.map((c) => (
                  <td key={c}>{c}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      ),
      at: '.foe.on .k-chip',
    },
    {
      h: 'Stockfish',
      p: 'The chess engine itself, held to about the rating you pick with the slider.',
      pic: (
        <div className="row3">
          <Art piece="wk" className="" />
        </div>
      ),
      at: '[data-foe=stockfish] h2',
    },
    {
      h: 'Time',
      p: 'With a clock, the engine waits as long as a person would. Without one it answers at once. The switch is in here.',
      pic: (
        <div className="paperbox">
          {[
            ['Takes its time', '0:06'],
            ['Answers at once', '0:00'],
          ].map(([name, time]) => (
            <p key={name} style={{ display: 'flex', gap: 30, justifyContent: 'space-between', margin: '0 0 8px', fontWeight: 600, color: 'inherit' }}>
              <span>{name}</span>
              <span>{time}</span>
            </p>
          ))}
        </div>
      ),
      at: '[data-pop=time]',
    },
    ...(from === null
      ? [
          {
            h: 'Opening',
            p: 'Pick one to practise it. A dot shows the book move, and the card shows the whole line.',
            pic: (
              <div className="row3">
                <Icon name="book" className="i" />
              </div>
            ),
            at: '[data-pop=line]',
          },
        ]
      : []),
    {
      h: 'Assist',
      p: 'How much the app helps you. Pick a level, or press one help to switch it on or off.',
      pic: (
        <div className="paperbox key">
          {HELP_TILES.slice(0, 6).map((t) => (
            <span key={t.id}>
              <Icon name={t.icon} />
              {t.name}
            </span>
          ))}
        </div>
      ),
      at: '.helps',
    },
    ...(from === null
      ? [
          {
            h: 'Endgame drills',
            p: 'Endgames from your own games, again, against full-strength Stockfish.',
            pic: (
              <div className="row3">
                <Art piece="wr" className="" />
              </div>
            ),
            at: '.psetup .strip',
          },
        ]
      : []),
  ];

  const start = () =>
    onStart({
      fen: from?.fen ?? null,
      color,
      level,
      assist,
      custom: assist === 'custom' ? custom : [],
      clock,
      book_line: from === null ? (line?.id ?? null) : null,
      ...(pace !== null && bot ? { pace } : {}),
    });

  return (
    <Wrapper held={held !== null}>
      <div className="topline">
        <h1>{from === null ? 'Pick your opponent' : `Play on from move ${String(fromMove)}`}</h1>
        <div className="r">
          {savedId !== null && (
            <p className="saved" role="status">
              Saved. <Link to={`/games/${String(savedId)}`}>Review it</Link> or find it under Games, Engine games.
            </p>
          )}
          <button type="button" className="btn quiet ask" aria-expanded={how} onClick={() => setHow(!how)}>
            <Icon name="ask" />
            How this works
          </button>
        </div>
      </div>
      {held !== null ? (
        <HeldGame {...held} />
      ) : (
        <>
          <section className="foes" id="foes" aria-label="Opponents">
            {OPPONENTS.map((o) => {
              const picked = o.id === foe;
              const record = suggestion.records.find((r) => r.opponent === o.id);
              const about = o.id === 'stockfish' ? 'The chess engine, held to a rating you pick.' : own ? `Plays like your ${o.kind} opponents.` : `Plays like a ${o.kind} opponent.`;
              const upNext = next !== null && opponentOf(next) === o.id;
              return (
                <section key={o.id} className={picked ? 'foe on' : 'foe'} data-foe={o.id} aria-label={o.name}>
                  <div className="in">
                    <h2>
                      <button type="button" aria-pressed={picked} onClick={() => pick(o.id)}>
                        {o.name}
                      </button>
                    </h2>
                    <p>{about}</p>
                    <Score record={record} />
                    {upNext && (
                      <p className="rec2" role="status">
                        Three wins in a row: {suggestion.next_label ?? `Level ${String(next)}`} is next.
                      </p>
                    )}
                    {picked && (
                      <div className="own">
                        {o.id === 'stockfish' ? (
                          <div className="rate">
                            <output>{(stockfish[rating]?.label ?? '').replace('Stockfish ', '')}</output>
                            <input type="range" min={0} max={Math.max(stockfish.length - 1, 0)} step={1} value={rating} aria-label="Stockfish rating" aria-valuetext={stockfish[rating]?.label} onChange={(e) => setRating(Number(e.target.value))} />
                          </div>
                        ) : (
                          <button ref={botButton} type="button" className="k-chip" aria-expanded={popFor === 'bot'} onClick={() => toggle('bot')}>
                            <span>{botName}</span>
                            <Icon name="down" />
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                  <Art piece={o.piece} />
                </section>
              );
            })}
          </section>
          <Pop open={popFor === 'bot'} anchor={botButton} onClose={closePop} label="Bot" wide>
            <BotCards engine={engine} own={own} onEngine={onEngine} />
            {engineError && <Problem error={engineError} />}
            <BotLines api={api} human={human} onStatus={onStatus} failure={remakeFailure} onFailure={setRemakeFailure} />
          </Pop>
          {error && <Problem error={error} />}
          <div className="setbar">
            <div className="setrow">
              <div className="sides" role="group" aria-label="You play">
                <span>
                  <small>You play</small>
                  <b>{color === 'white' ? 'White' : color === 'black' ? 'Black' : 'Random'}</b>
                </span>
                {(
                  [
                    ['white', 'w', ['wk']],
                    ['black', 'b', ['bk']],
                    ['random', 'r', ['wk', 'bk']],
                  ] as const
                ).map(([id, cls, pieces]) => (
                  <button key={id} type="button" className={`man ${cls}`} aria-pressed={color === id} aria-label={id === 'white' ? 'White' : id === 'black' ? 'Black' : 'Random'} onClick={() => setColor(id)}>
                    {pieces.map((p) => (
                      <svg key={p} viewBox="0 0 40 40" aria-hidden="true">
                        <use href={`#pc-${p}`} />
                      </svg>
                    ))}
                  </button>
                ))}
              </div>
              <button ref={timeButton} type="button" className="opt" data-pop="time" aria-expanded={popFor === 'time'} onClick={() => toggle('time')}>
                <span>
                  <small>{bot ? `Time · the engine ${paced ? 'takes its time' : 'answers at once'}` : 'Time'}</small>
                  <b>{timeName(clock)}</b>
                </span>
                <Icon name="down" />
              </button>
              {from === null && (
                <button ref={lineButton} type="button" className="opt" data-pop="line" aria-expanded={popFor === 'line'} onClick={() => toggle('line')}>
                  <span>
                    <small>Opening</small>
                    <b>{line?.name ?? 'Any'}</b>
                  </span>
                  <Icon name="down" />
                </button>
              )}
              <button type="button" className="btn start" disabled={engineBusy} onClick={start}>
                Start game
              </button>
            </div>
            {plays !== undefined && (
              <p className="plays" data-testid="plays">
                {plays}
              </p>
            )}
            <div className="setrow">
              <AssistRow
                level={assist}
                on={on}
                book={from === null}
                onLevel={(l) => {
                  if (l === 'custom') {
                    setCustom(on);
                  }
                  setAssist(l);
                }}
                onTiles={(ticks) => {
                  setCustom(ticks);
                  setAssist(levelOf(ticks));
                }}
              />
            </div>
            <Pop open={popFor === 'time'} anchor={timeButton} onClose={closePop} label="Time" wide>
              <TimeWindow
                clock={clock}
                bot={bot}
                paced={paced}
                onPace={() => setPace(!paced)}
                onPick={(control) => {
                  setClock(control);
                  setPace(null);
                  if (control !== 'unlimited') {
                    setPopFor(null);
                  }
                }}
              />
            </Pop>
            <Pop open={popFor === 'line'} anchor={lineButton} onClose={closePop} label="Opening" wide>
              <OpeningWindow
                chosen={line}
                onChoose={(chosen, side) => {
                  setLine(chosen);
                  if (side) {
                    setColor(side);
                  }
                  if (chosen !== null) {
                    setPopFor(null);
                  }
                }}
              />
            </Pop>
          </div>
        </>
      )}
      {from === null ? (
        <Drills onStart={onDrill} />
      ) : (
        <section className="strip start" aria-label="Where you start" data-testid="from-position" data-fen={from.fen}>
          <div className="mini">
            <MiniBoard fen={from.fen} side={from.side === 'black' ? 'black' : 'white'} label="The position you came from" />
          </div>
          <div>
            <h2>You start here</h2>
            <p>{`Move ${String(fromMove)} of your game. ${fromWhite ? 'White' : 'Black'} is to move.`}</p>
          </div>
          {from.game !== null && (
            <Link className="btn quiet" to={`/games/${String(from.game)}${from.ply === null ? '' : `?move=${String(from.ply)}`}`}>
              Back to the review
            </Link>
          )}
        </section>
      )}
      {how && <Tour steps={steps} onClose={() => setHow(false)} />}
    </Wrapper>
  );
}

/** The page: a landmark named New game, except while a held game asks what happens to it. */
function Wrapper({ held, children }: { held: boolean; children: ReactNode }) {
  return held ? (
    <div className="page psetup">{children}</div>
  ) : (
    <section className="page psetup" aria-label="New game">
      {children}
    </section>
  );
}
