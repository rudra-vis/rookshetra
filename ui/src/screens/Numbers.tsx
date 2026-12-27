import { Link } from 'react-router';
import text from '../../../docs/numbers-in-short.md?raw';
import { Markdown } from './markdown';

/** "How the numbers work" in plain words. Every rule in detail is `docs/how-the-numbers-work.md`, linked at the end. */
export function Numbers() {
  return (
    <div className="numbers">
      <p>
        <Link to="/about">Back to About</Link>
      </p>
      <Markdown text={text} />
    </div>
  );
}
