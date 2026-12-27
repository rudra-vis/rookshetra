import type { GameReview, ReviewGrade } from '../api/client';
import { GradeMark } from './GradeMark';
import { GRADE_NAME, GRADES } from './grades';

/** How many moves of each grade a side played. */
export function gradeCounts(review: GameReview, color: string): Record<ReviewGrade, number> {
  const counts = Object.fromEntries(GRADES.map((g) => [g, 0])) as Record<ReviewGrade, number>;
  for (const m of review.moves) {
    if (m.color === color && m.grade !== null) {
      counts[m.grade] = (counts[m.grade] ?? 0) + 1;
    }
  }
  return counts;
}

function percent(accuracy: number | null): { text: string; title: string | undefined } {
  return accuracy === null
    ? { text: '–', title: undefined }
    : { text: `${Math.round(accuracy)}%`, title: `${accuracy.toFixed(1)} out of 100` };
}

/** Both players' accuracy and the grades each of them played. */
export function ReviewSummary({ review }: { review: GameReview }) {
  const g = review.game;
  const white = gradeCounts(review, 'white');
  const black = gradeCounts(review, 'black');
  const accuracy = { white: percent(review.accuracy.white), black: percent(review.accuracy.black) };
  const mine = g.my_color;
  const header = (name: string, color: 'white' | 'black') => `${name}${mine === color ? ' (you)' : ''}`;
  return (
    <section className="summary-panel" aria-labelledby="summary-title">
      <h2 id="summary-title">The game in numbers</h2>
      <div className="table-wrap" role="region" aria-label="The game in numbers table" tabIndex={0}>
        <table>
          <thead>
            <tr>
              <th scope="col">Move grade</th>
              <th scope="col" className="num">
                {header(g.white, 'white')}
              </th>
              <th scope="col" className="num">
                {header(g.black, 'black')}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <th scope="row">Accuracy</th>
              <td className="num" data-tip={accuracy.white.title}>
                {accuracy.white.text}
              </td>
              <td className="num" data-tip={accuracy.black.title}>
                {accuracy.black.text}
              </td>
            </tr>
            {GRADES.map((grade) => (
              <tr key={grade} data-grade={grade}>
                <th scope="row">
                  <span className="grade-cell">
                    <GradeMark grade={grade} />
                    {GRADE_NAME[grade]}
                  </span>
                </th>
                <td className="num">{white[grade]}</td>
                <td className="num">{black[grade]}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
