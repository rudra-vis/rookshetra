import type { ReviewGrade } from '../api/client';
import { GRADE_TEXT_MARK } from './grades';

/** Small drawn marks for the four grades that have no text mark. 16 by 16, drawn in the text colour. */
function Drawn({ grade }: { grade: ReviewGrade }) {
  const common = { viewBox: '0 0 16 16', width: '1em', height: '1em', 'aria-hidden': true, focusable: false } as const;
  switch (grade) {
    case 'excellent':
      // a check mark
      return (
        <svg {...common}>
          <path d="M3 8.5 6.5 12 13 4.5" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      );
    case 'good':
      // a ring with a dot in it
      return (
        <svg {...common}>
          <circle cx="8" cy="8" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.8" />
          <circle cx="8" cy="8" r="1.8" fill="currentColor" />
        </svg>
      );
    case 'book':
      // an open book
      return (
        <svg {...common}>
          <path d="M8 4.2C6.6 3.3 4.6 3 2.5 3.2v8.6c2.1-.2 4.1.1 5.5 1M8 4.2c1.4-.9 3.4-1.2 5.5-1v8.6c-2.1-.2-4.1.1-5.5 1M8 4.2v8.6" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
        </svg>
      );
    default:
      // miss: a cross
      return (
        <svg {...common}>
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
        </svg>
      );
  }
}

/** The mark of a grade. Decorative: the grade's name is always written next to it. */
export function GradeMark({ grade }: { grade: ReviewGrade }) {
  const text = GRADE_TEXT_MARK[grade];
  return (
    <span className="grade-mark" data-grade={grade} aria-hidden="true">
      {text ?? <Drawn grade={grade} />}
    </span>
  );
}
