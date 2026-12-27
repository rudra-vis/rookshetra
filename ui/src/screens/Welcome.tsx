import { type FormEvent, type ReactNode, useState } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type Settings, toFailure } from '../api/client';
import { Loading, Problem } from './Feedback';
import { Art } from '../look/Sprite';
import { FetchButton, FetchStatus } from './FetchGames';
import { ImportFile } from './ImportFile';
import { useImportRun } from './ImportRun';
import { QueueLine } from './QueueLine';
import { SessionDone, Today } from './Today';
import { useTodaySession } from './todaySession';
import { useLoad } from './useLoad';
import './today.css';

const NAME = /^[A-Za-z0-9_-]{2,30}$/;

/** What the form can tell before asking the app: the same rules the app checks again. */
export function checkSettings(s: Settings): string | null {
  const lichess = s.lichess_username.trim();
  const chesscom = s.chesscom_username.trim();
  const email = s.contact_email.trim();
  if (!lichess && !chesscom) {
    return 'Enter your Lichess or Chess.com name (or both).';
  }
  if (lichess && !NAME.test(lichess)) {
    return 'A Lichess name has 2 to 30 letters, digits, - or _.';
  }
  if (chesscom && !NAME.test(chesscom)) {
    return 'A Chess.com name has 2 to 30 letters, digits, - or _.';
  }
  // each user gives their own: with one shared contact, a site that blocks it would block everybody (Step 10bt)
  if (!email) {
    return 'Enter your email address. Lichess and Chess.com can then reach you if something goes wrong.';
  }
  if (!/^[^\s@]+@[^\s@.]+(\.[^\s@.]+)+$/.test(email)) {
    return 'That does not look like an email address (name@host.tld).';
  }
  return null;
}

/** The big piece and the words of the dark square on the first page. */
function Hero({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="sq hero">
      <div className="in">
        <h1>{title}</h1>
        <p>{children}</p>
      </div>
      <Art piece="wk" />
    </section>
  );
}

function Form({ initial, onSaved }: { initial: Settings; onSaved: (saved: Settings) => void }) {
  const api = useApi();
  const [form, setForm] = useState(initial);
  const [problem, setProblem] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);

  const { reset, start } = useImportRun();

  // a functional update: two edits before the next render (autofill) must not undo each other
  const set = (key: keyof Settings) => (e: { target: { value: string } }) => {
    const value = e.target.value;
    setForm((current) => ({ ...current, [key]: value }));
  };

  async function submit(e: FormEvent) {
    e.preventDefault();
    const invalid = checkSettings(form);
    if (invalid) {
      setProblem({ code: 'invalid_settings', message: invalid });
      return;
    }
    setProblem(null);
    setSaving(true);
    try {
      const saved = await api.saveSettings(form);
      reset();
      // the first fetch starts at once; Today then shows the account and the progress
      void start();
      onSaved(saved);
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
      setSaving(false);
    }
  }

  return (
    <div className="page fill" id="welcome">
      <div className="wq">
        <Hero title="Welcome to Rookshetra">
          Rookshetra finds the mistakes in your own games and turns them into training. Tell it where you play, and it will fetch your games. Everything stays on this computer.
        </Hero>
        <section className="sq wside" aria-label="Where you play">
          <form className="in" onSubmit={submit} noValidate aria-describedby={problem ? 'form-problem' : undefined}>
            <h2>Where do you play?</h2>
            <div className="fld">
              <label htmlFor="lichess">Your Lichess name</label>
              <input id="lichess" name="lichess" autoComplete="off" spellCheck={false} value={form.lichess_username} onChange={set('lichess_username')} />
            </div>
            <div className="fld">
              <label htmlFor="chesscom">Your Chess.com name</label>
              <input id="chesscom" name="chesscom" autoComplete="off" spellCheck={false} value={form.chesscom_username} onChange={set('chesscom_username')} />
            </div>
            <div className="fld">
              <label htmlFor="email">Your email address</label>
              <input id="email" name="email" type="email" required autoComplete="email" aria-describedby="email-help" value={form.contact_email} onChange={set('contact_email')} />
              <small id="email-help">
                Lichess and Chess.com ask who is fetching games so they can reach you if something goes wrong. It is sent only to them.
              </small>
            </div>
            {problem && (
              <p id="form-problem" className="wbad" role="alert">
                <strong>Something went wrong.</strong> {problem.message}
              </p>
            )}
            <div className="foot">
              <button type="submit" className="btn" disabled={saving}>
                {saving ? 'Saving…' : 'Save and import my games'}
              </button>
            </div>
          </form>
        </section>
      </div>
      <QueueLine />
      <ImportFile />
    </div>
  );
}

/** "Lichess: ann · Chess.com: ann_cc": the accounts that are saved. */
function accountsLine(s: Settings): string {
  return [s.lichess_username && `Lichess: ${s.lichess_username}`, s.chesscom_username && `Chess.com: ${s.chesscom_username}`]
    .filter(Boolean)
    .join(' · ');
}

/**
 * With an account saved: Today once a game is analysed (Step 10t), else the accounts, Fetch new
 * games with its status line, and the ways on. A Today that cannot be read leaves the old page.
 */
function Accounts({ settings }: { settings: Settings }) {
  const api = useApi();
  const [today] = useLoad(() => api.todayPage());
  const session = useTodaySession();
  if (session?.done) {
    // the end of a session shows at once, not after the page is read again
    return <SessionDone summary={session.summary} />;
  }
  if (today.status === 'loading') {
    return (
      <div className="page">
        <Loading what="your day" />
      </div>
    );
  }
  if (today.status === 'ready' && today.data.analysed > 0) {
    return <Today page={today.data} accounts={accountsLine(settings)} />;
  }
  return (
    <div className="page fill" id="welcome">
      <div className="wq">
        <Hero title="Welcome back">{accountsLine(settings)}</Hero>
        <section className="sq wside" aria-label="Your games">
          <div className="in">
            <h2>Your games</h2>
            <FetchStatus />
            <p>
              {`The engine analyses ${settings.analyse_newest === 0 ? 'every game' : `the newest ${String(settings.analyse_newest)} games`} on its own. `}
              <Link to="/settings">Change it in Settings</Link>
            </p>
            <div className="foot">
              <div className="row">
                <FetchButton className="btn" />
                <Link className="btn alt" to="/games">
                  See my games
                </Link>
              </div>
              <Link className="link2" to="/settings">
                Change my names
              </Link>
            </div>
          </div>
        </section>
      </div>
      <ImportFile />
    </div>
  );
}

/** The first screen: where do you play? Once you have said, it is where you fetch new games. */
export function Welcome() {
  const api = useApi();
  const [settings, reload] = useLoad(() => api.getSettings());
  const [saved, setSaved] = useState<Settings | null>(null);
  if (settings.status === 'loading') {
    return (
      <div className="page">
        <Loading what="your settings" />
      </div>
    );
  }
  if (settings.status === 'error') {
    return (
      <div className="page">
        <Problem error={settings.error} onRetry={reload} />
      </div>
    );
  }
  const current = saved ?? settings.data;
  if (current.lichess_username || current.chesscom_username) {
    return <Accounts settings={current} />;
  }
  return <Form initial={current} onSaved={setSaved} />;
}
