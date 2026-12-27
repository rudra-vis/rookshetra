import { useNavigate } from 'react-router';
import { endSession, nextStep, useTodaySession } from '../screens/todaySession';

/** The small bar over every screen while a Start session is walking through today (Step 10t). */
export function SessionBar() {
  const session = useTodaySession();
  const navigate = useNavigate();
  if (session === null || session.done) {
    return null;
  }
  const total = session.steps.length;
  const step = session.steps[session.at];
  const last = session.at + 1 >= total;
  const next = () => {
    const to = nextStep();
    void navigate(to ?? '/');
  };
  return (
    <div className="session-bar" role="region" aria-label="Today's session">
      <span className="session-count">
        {session.at + 1} of {total}
      </span>
      <span
        role="progressbar"
        aria-label="Session progress"
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={session.at + 1}
        className="session-track"
      >
        <span className="session-fill" style={{ width: `${((session.at + 1) / total) * 100}%` }} />
      </span>
      <span className="session-label">{step?.label}</span>
      <button type="button" className="button" onClick={next}>
        {last ? 'Finish' : 'Next'}
      </button>
      <button
        type="button"
        className="button secondary"
        onClick={() => {
          endSession();
        }}
      >
        Stop
      </button>
    </div>
  );
}
