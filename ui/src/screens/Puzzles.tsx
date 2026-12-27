import { Link, useParams } from 'react-router';
import { useApi } from '../api/context';
import type { PuzzleList } from '../api/client';
import { Empty, Loading, Problem } from './Feedback';
import { PracticeSection } from './Practice';
import { Hub } from './PuzzleHub';
import { Solve } from './PuzzleSolve';
import { useLoad } from './useLoad';

function Loaded({ id, list }: { id: number; list: PuzzleList }) {
  const api = useApi();
  const [view, reload] = useLoad(() => api.getPuzzle(id));
  if (view.status === 'loading') {
    return (
      <div className="page">
        <Loading what="the puzzle" />
      </div>
    );
  }
  if (view.status === 'error') {
    return (
      <div className="page">
        <Problem error={view.error} onRetry={reload} />
      </div>
    );
  }
  return <Solve key={view.data.id} view={view.data} list={list} />;
}

/** The hub and a puzzle share one route; the list is read again each time the address changes (B-180). */
export function Puzzles() {
  const { id } = useParams();
  return <PuzzlesScreen key={id ?? 'hub'} id={id} />;
}

function PuzzlesScreen({ id }: { id: string | undefined }) {
  const api = useApi();
  const [list, reload] = useLoad(() => api.listPuzzles());
  if (list.status === 'loading') {
    return (
      <div className="page">
        <Loading what="your puzzles" />
      </div>
    );
  }
  if (list.status === 'error') {
    return (
      <div className="page">
        <Problem error={list.error} onRetry={reload} />
      </div>
    );
  }
  if (list.data.puzzles.length === 0) {
    return (
      <div className="page">
      <Empty title="No puzzles yet">
        <p>Puzzles are made from your own mistakes. Open a game and analyse it, and the engine will look for them.</p>
        <Link className="button" to="/games">
          Pick a game to analyse
        </Link>
        <PracticeSection />
      </Empty>
      </div>
    );
  }
  if (id === undefined) {
    return <Hub list={list.data} />;
  }
  return <Loaded key={id} id={Number(id)} list={list.data} />;
}
