import { GradeMark } from './GradeMark';
import { GRADE_MEANING, GRADE_NAME, GRADES } from './grades';

/** The ten grades with their marks and colours; opens and closes. */
export function GradeLegend() {
  return (
    <details className="legend">
      <summary>What the colours and marks mean</summary>
      <ul>
        {GRADES.map((g) => (
          <li key={g} data-grade={g}>
            <GradeMark grade={g} />
            <strong>{GRADE_NAME[g]}</strong> <span>{GRADE_MEANING[g]}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}
