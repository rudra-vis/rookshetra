import { Link } from 'react-router';
import { useApi } from '../api/context';
import type { DrillStart, DrillView } from '../api/client';
import { Choose } from '../look/Choose';
import { ASSIST_LEVELS, AssistTicks } from './assist';
import { MAIN_CONTROLS, MORE_CONTROLS, controlName } from './clocks';
import { Problem } from './Feedback';
import { type DrillChoice, chooseDrill, useDrillChoice } from './session';
import { useLoad } from './useLoad';
import { dayText } from './words';

function when(drill: DrillView): string {
  return `back on ${dayText(drill.due_on ?? '')}`;
}

const CLOCKS = [...MAIN_CONTROLS, ...MORE_CONTROLS.flatMap((g) => g.controls.filter((c) => !(MAIN_CONTROLS as readonly string[]).includes(c)))].map((c) => ({ value: c, name: c === 'unlimited' ? 'No clock' : controlName(c, true) }));
const HELPS = ASSIST_LEVELS.map((a) => ({ value: a.id, name: a.label }));

/** The help and the clock a drill starts with. */
export function DrillOptions() {
  const { assist, custom, clock } = useDrillChoice();
  return (
    <>
      <span className="dopt">
        Drill help
        <Choose label="Drill help" value={assist} choices={HELPS} onChoose={(next) => chooseDrill({ assist: next })} />
      </span>
      {assist === 'custom' && <AssistTicks ticked={custom} onChange={(ticked) => chooseDrill({ custom: ticked })} />}
      <span className="dopt">
        Drill clock
        <Choose label="Drill clock" value={clock} choices={CLOCKS} onChoose={(next) => chooseDrill({ clock: next })} />
      </span>
    </>
  );
}

/** What starting this drill asks for, with the chosen help and clock. */
export function drillStartOf(drill: DrillView, choice: DrillChoice): DrillStart {
  return { game_id: drill.game_id, ply: drill.ply, assist: choice.assist, custom: choice.assist === 'custom' ? choice.custom : [], clock: choice.clock };
}

/** "Endgame drills" under the Play menu (Steps 10l, 10ax): one line with the first drill; all of them are in the list with the puzzles (Step 10bf). */
export function Drills({ onStart }: { onStart: (start: DrillStart) => void }) {
  const api = useApi();
  const [loaded, reload] = useLoad(() => api.drillsList());
  const choice = useDrillChoice();

  if (loaded.status !== 'ready') {
    return (
      <section className="strip" aria-label="Endgame drills">
        <span className="pic">
          <svg viewBox="0 0 40 40" aria-hidden="true">
            <use href="#pc-wr" />
          </svg>
        </span>
        <div>
          <h2>Endgame drills</h2>
          {loaded.status === 'loading' ? <p>Loading your endgames…</p> : <Problem error={loaded.error} onRetry={reload} />}
        </div>
      </section>
    );
  }
  const { drills, due, waiting } = loaded.data;
  const first = drills[0];
  const after = waiting > 0 ? ` ${String(waiting)} more endgame${waiting === 1 ? '' : 's'} after analysis.` : '';
  const back = first !== undefined && !first.due && first.due_on !== null ? ` (${when(first)})` : '';
  return (
    <section className="strip" aria-label="Endgame drills">
      <span className="pic">
        <svg viewBox="0 0 40 40" aria-hidden="true">
          <use href="#pc-wr" />
        </svg>
      </span>
      <div>
        <h2>Endgame drills</h2>
        {first === undefined ? (
          <p>{`No endgame drills yet. They come from your analysed games that reach an endgame.${after}`}</p>
        ) : (
          <p>{`${due > 0 ? `${String(due)} due today` : 'None due today'}: ${first.text}${back}.${after}`}</p>
        )}
      </div>
      {first !== undefined && (
        <button type="button" className="btn quiet" aria-label={`Play it: the drill ${first.text}, ${dayText(first.date)}`} onClick={() => onStart(drillStartOf(first, choice))}>
          Play it
        </button>
      )}
      {first !== undefined && (
        <Link className="btn quiet" to="/puzzles?all=1&view=endgames">
          All drills
        </Link>
      )}
    </section>
  );
}
