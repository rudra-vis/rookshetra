// The Stats tab of the first card (Step 10bm): the opening, the speed, the time, each side's longest
// think, best and worst move, and how often each grade was given. A move and a count can be pressed.
import { type CSSProperties, Fragment } from 'react';
import { Link } from 'react-router';
import type { GameReview, ReviewGrade, ReviewMove } from '../api/client';
import { Icon } from '../look/icons';
import { moveName } from './CardInfo';
import type { CardShows } from './cardChoice';
import { type Colour, durationWords, movesMade, openingWords } from './cardFacts';
import { describeSpeed } from './clocks';
import { GRADE_NAME, GRADES } from './grades';
import { kindWords, statsOf } from './moveSets';
import { treePath } from './Openings';
import { GradeBadge } from './PlayBoard';
import { gradeCounts } from './ReviewSummary';

/** The colours in the order the card tells them: you first, else White first. */
function order(review: GameReview): [Colour, Colour] {
  return !review.game.study && review.game.my_color === 'black' ? ['black', 'white'] : ['white', 'black'];
}

/** "You" and "Opponent" when the game has a you, else White and Black. */
function columnName(review: GameReview, colour: Colour): string {
  if (review.game.study || review.game.my_color === null) {
    return colour === 'white' ? 'White' : 'Black';
  }
  return review.game.my_color === colour ? 'You' : 'Opponent';
}

/** Where the Games screen shows only this speed, in the list this game is in. */
function speedLink(review: GameReview): string {
  const g = review.game;
  const out = new URLSearchParams({ q: g.speed });
  if (g.study || g.engine) {
    out.set('view', g.engine ? 'engine' : 'study');
  }
  return `/games?${out.toString()}`;
}

interface Props {
  review: GameReview;
  shows: CardShows;
  onMove: (move: ReviewMove) => void;
  onCount: (grade: ReviewGrade, colour: Colour) => void;
}

export function GameStats({ review, shows, onMove, onCount }: Props) {
  const g = review.game;
  const columns = order(review);
  const sides = columns.map((colour) => ({ colour, s: statsOf(review, colour), n: gradeCounts(review, colour) }));
  const opening = openingWords(g);
  const speed = g.speed === 'unknown' || g.speed === '' ? null : describeSpeed(g);
  const made = movesMade(review);
  const timed = sides.some(({ s }) => s.total !== null);
  const happened = GRADES.filter((grade) => sides.some(({ n }) => n[grade] > 0));
  const move = (m: ReviewMove | null, note: string) =>
    m === null ? (
      <span className="rv-zero">none</span>
    ) : (
      <button type="button" className="rv-lk" onClick={() => onMove(m)}>
        <span>{moveName(m)}</span>
        {note !== '' && <small>{note}</small>}
      </button>
    );
  return (
    <div className="rv-statsbox" data-testid="rv-stats">
      <div className="rv-stats">
        {shows.opening && opening !== null && g.opening_family !== null && (
          <>
            <span className="rv-lab">Opening</span>
            <Link className="rv-lk rv-wide" data-testid="card-opening" to={treePath(g.opening_family, g.my_color === 'black' ? 'black' : 'white')}>
              <span>{opening}</span>
              <Icon name="right" />
            </Link>
          </>
        )}
        {speed !== null && (
          <>
            <span className="rv-lab">Speed</span>
            <Link className="rv-lk rv-wide" to={speedLink(review)}>
              <span>{speed}</span>
              <Icon name="right" />
            </Link>
          </>
        )}
        <span />
        {sides.map(({ colour }) => (
          <span key={colour} className="rv-hd">
            {columnName(review, colour)}
          </span>
        ))}
        {shows.number && (
          <div className="rv-row" data-testid="card-number">
            <span className="rv-lab">Moves</span>
            {sides.map(({ colour }) => (
              <span key={colour}>{made[colour]}</span>
            ))}
          </div>
        )}
        {shows.time && timed && (
          <div className="rv-row" data-testid="card-time">
            <span className="rv-lab">Time used</span>
            {sides.map(({ colour, s }) => (
              <span key={colour}>{s.total === null ? '–' : durationWords(s.total)}</span>
            ))}
            <span className="rv-lab">Longest</span>
            {sides.map(({ colour, s }) => (
              <Fragment key={colour}>{move(s.longest?.move ?? null, s.longest === null ? '' : durationWords(s.longest.ms))}</Fragment>
            ))}
          </div>
        )}
        {review.analysed && (
          <>
            <div className="rv-row" role="group" aria-label="Best move">
              <span className="rv-lab">Best move</span>
              {sides.map(({ colour, s }) => (
                <Fragment key={colour}>{move(s.best, '')}</Fragment>
              ))}
            </div>
            <div className="rv-row" role="group" aria-label="Worst move">
              <span className="rv-lab">Worst move</span>
              {sides.map(({ colour, s }) => (
                <Fragment key={colour}>{move(s.worst?.move ?? null, s.worst === null || s.worst.drop <= 0 ? '' : `−${String(s.worst.drop)}`)}</Fragment>
              ))}
            </div>
          </>
        )}
      </div>
      {shows.grades && review.analysed && happened.length > 0 && (
        <table className="rv-grades" aria-label="Grade counts" style={{ '--names': `${(4300 / (43 + 30 * happened.length)).toFixed(1)}%` } as CSSProperties}>
          <thead>
            <tr>
              <th scope="col">
                <span className="visually-hidden">Side</span>
              </th>
              {happened.map((grade) => (
                <th key={grade} scope="col" aria-label={GRADE_NAME[grade]} data-tip={GRADE_NAME[grade]}>
                  <GradeBadge grade={grade} />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {sides.map(({ colour, n }) => {
              const who = columnName(review, colour);
              return (
                <tr key={colour}>
                  <th scope="row">{who === 'Opponent' ? 'Them' : who}</th>
                  {happened.map((grade) => (
                    <td key={grade}>
                      {n[grade] > 0 ? (
                        <button type="button" aria-label={`Show ${who}: ${String(n[grade])} ${kindWords(grade, n[grade])}`} onClick={() => onCount(grade, colour)}>
                          {n[grade]}
                        </button>
                      ) : (
                        <span className="rv-zero">0</span>
                      )}
                    </td>
                  ))}
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
