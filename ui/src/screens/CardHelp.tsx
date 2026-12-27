import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { BoardPicture } from '../api/client';
import { Board } from '../board/Board';
import { squaresOf } from '../board/marks';
import { Icon } from '../look/icons';
import { EXAMPLE, EXAMPLE_TRAP } from './cardExample';
import { type LineAt, linesOf } from './cardLines';
import { GRADE_NAME, GRADES } from './grades';
import { Bar, GradeBadge, moveLabel } from './PlayBoard';
import { CardParts } from './ReviewCard';
import type { ReviewGrade } from '../api/client';
import './help.css';

/** The parts of the example, in the order of their numbers. */
const PARTS = [
  ['The move', '7... Bxg4 is Black’s 7th move: the bishop takes on g4. White’s 7th would be “7.” with one dot.'],
  ['The grade', 'How much the move gave away. All ten are under “The signs”.'],
  ['Your chance to win', 'Always yours, before → after. Here it goes up: their mistake helps you.'],
  ['Why', 'The reason, in one sentence. Point at an underlined one and the board plays it, move by move.'],
  ['Better', 'What the computer would play, and how it goes on if both sides play their best. Point at a move to see it.'],
  ['Can you take it?', 'Only there when a piece looks free. The moves show what happens if you take it.'],
  ['The bar and the score', 'Who is ahead, counted in pawns: + is White, − is Black. Here −3.3: Black is about 3 pawns ahead.'],
  ['On the board', 'Orange squares: the move that was played. Green arrow: the better move.'],
] as const;

const GRADE_WORDS: Record<ReviewGrade, string> = {
  brilliant: 'the best move, and it gives up material for a win',
  great: 'the only move that keeps the position good',
  best: 'the computer’s first choice',
  excellent: 'almost as good as the best move',
  good: 'a fine move that gave up very little',
  book: 'a known opening move',
  inaccuracy: 'a small slip',
  mistake: 'gave away a lot',
  miss: 'did not use the other side’s slip',
  blunder: 'threw the game away',
};

const WRITTEN = [
  ['K Q R B N', 'king, queen, rook, bishop, knight'],
  ['e4', 'no letter: a pawn moves to e4'],
  ['Nf3', 'the knight moves to f3'],
  ['Bxg4', 'x: the bishop takes on g4'],
  ['Qh4+', '+: check'],
  ['Qf2#', '#: checkmate'],
  ['O-O', 'castles short; O-O-O is long'],
  ['e8=Q', 'the pawn becomes a queen'],
  ['7.  7...', 'White’s 7th move, Black’s 7th move'],
] as const;

const WORTH = [
  ['Pawn', '1 point'],
  ['Knight', '3 points'],
  ['Bishop', '3 points'],
  ['Rook', '5 points'],
  ['Queen', '9 points'],
] as const;

/** One real card with its parts numbered. It is drawn by the card's own code, so it looks and works like the card. */
function Example() {
  const [pointed, setPointed] = useState<LineAt | null>(null);
  const [pressed, setPressed] = useState<LineAt | null>(null);
  const [picture, setPicture] = useState<BoardPicture | null>(null);
  const { move, graph } = EXAMPLE;
  const lines = linesOf(move, EXAMPLE_TRAP);
  const at = pointed ?? pressed;
  const step = at === null ? undefined : lines[at.of]?.steps[at.i];
  const seen = picture ?? step ?? null;
  const grade = move.grade ?? 'mistake';
  return (
    <div className="help-cols">
      <div>
        <p className="cap">An example: you are White. Black’s bishop has just taken your pawn on g4.</p>
        <div className="help-board">
          <Bar point={graph[1]} orientation="white" />
          <div className="bbd">
            <Board
              fen={seen?.fen ?? move.fen_after}
              orientation="white"
              label={step === undefined ? 'The example: the position after 7... Bxg4' : `The example: the position after ${step.san}`}
              moveMarks={seen === null ? { ...squaresOf(move.uci), grade } : null}
              lastMove={seen !== null && seen.uci !== null ? squaresOf(seen.uci) : null}
              arrow={seen === null && move.better !== null ? squaresOf(move.better.uci) : null}
            />
          </div>
          <i className="help-n on-bar">7</i>
          <i className="help-n on-board">8</i>
        </div>
      </div>
      <section className="help-card" aria-label="The example’s card">
        <div className="say">
          <div className="in rv-card rv-near">
            <div className="k-top">
              <GradeBadge grade={grade} />
              <span className="when">{`${moveLabel(move.ply + 1, move.san)} · their move`}</span>
            </div>
            <h2>{GRADE_NAME[grade]}</h2>
            <CardParts move={move} trap={EXAMPLE_TRAP} on={{ lines, at, pressed, onPoint: setPointed, onPress: setPressed, onShow: setPicture }} />
          </div>
        </div>
      </section>
      <ol className="help-list" aria-label="The parts of the card">
        {PARTS.map(([name, words], i) => (
          <li key={name}>
            <i className="help-n">{i + 1}</i>
            <b>{name}</b>
            <span>{words}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** What the marks, the letters of a move and the points stand for. */
function Signs() {
  const row = (name: string, words: string) => (
    <li key={name} className="kv">
      <b>{name}</b> <span>{words}</span>
    </li>
  );
  return (
    <div className="help-three">
      <section>
        <h3>The ten grades, best first</h3>
        <ul aria-label="The ten grades, best first">
          {GRADES.map((g) => (
            <li key={g} className="gr">
              <GradeBadge grade={g} />
              <b>{GRADE_NAME[g]}</b> <span>{GRADE_WORDS[g]}</span>
            </li>
          ))}
        </ul>
      </section>
      <section>
        <h3>How a move is written</h3>
        <ul aria-label="How a move is written">{WRITTEN.map(([name, words]) => row(name, words))}</ul>
      </section>
      <section>
        <h3>What the pieces are worth</h3>
        <ul aria-label="What the pieces are worth">{WORTH.map(([name, words]) => row(name, words))}</ul>
        <p>“Loses 2 points of material” is like giving a rook (5) for a bishop (3).</p>
        <p>The score counts in pawns too: +1.0 means White is about one pawn ahead.</p>
      </section>
    </div>
  );
}

/**
 * "How to read the card" (Step 10br): one example with its parts numbered, and what the signs mean. It stands over the
 * whole window; Escape, the cross, "Got it" and a press beside it close it, and the keys of the screen under it rest.
 */
export function CardHelp({ onClose }: { onClose: () => void }) {
  const [page, setPage] = useState<'card' | 'signs'>('card');
  const box = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    // the screen under it cannot be reached by the pointer, the keyboard or a screen reader
    const under = document.getElementById('root');
    const before = document.activeElement;
    under?.setAttribute('inert', '');
    box.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        close.current();
      } else if (!box.current?.contains(e.target as Node)) {
        e.stopPropagation();
      }
    };
    document.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('keydown', onKey, true);
      under?.removeAttribute('inert');
      if (before instanceof HTMLElement) {
        before.focus();
      }
    };
  }, []);
  return createPortal(
    <>
      <div className="help-veil" onClick={onClose} />
      <div ref={box} className="card-help" role="dialog" aria-modal="true" aria-label="How to read the card" tabIndex={-1} onKeyDown={(e) => e.stopPropagation()}>
        <header>
          <h2>How to read the card</h2>
          <div className="pair" role="group" aria-label="Pages">
            <button type="button" aria-pressed={page === 'card'} onClick={() => setPage('card')}>
              The card
            </button>
            <button type="button" aria-pressed={page === 'signs'} onClick={() => setPage('signs')}>
              The signs
            </button>
          </div>
          <span className="gap" />
          <button type="button" className="ic" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="help-body" key={page}>
          {page === 'card' ? <Example /> : <Signs />}
        </div>
        <footer>
          <span>Open this any time with the ? on the card.</span>
          <button type="button" className="btn main" onClick={onClose}>
            Got it
          </button>
        </footer>
      </div>
    </>,
    document.body,
  );
}
