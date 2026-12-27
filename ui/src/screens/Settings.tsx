import { useEffect, useRef, useState, type CSSProperties, type FormEvent } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type AppInfo, type Settings as SettingsData, toFailure } from '../api/client';
import { Choose } from '../look/Choose';
import { applyTheme } from '../look/theme';
import { Switch } from '../look/Pop';
import { AboutMe } from './AboutMe';
import { Loading, Problem } from './Feedback';
import { Tablebases } from './Tablebases';
import { useLoad } from './useLoad';
import { checkSettings } from './Welcome';
import './settings.css';

const MIN_DEPTH = 4;
const MAX_DEPTH = 30;
/** The move map searches every legal move at once, so it stops sooner. */
const MIN_MAP_DEPTH = 4;
const MAX_MAP_DEPTH = 20;

/** The choices of "Analyse on its own" (Step 10ba); 0 is all. */
const ANALYSE_CHOICES: [number, string][] = [
  [10, 'The newest 10 games'],
  [50, 'The newest 50 games'],
  [100, 'The newest 100 games'],
  [200, 'The newest 200 games'],
  [0, 'All games'],
];

const THEMES: [string, string][] = [
  ['system', 'Like the computer'],
  ['dark', 'Dark'],
  ['light', 'Light'],
];

/** A word for how long a search takes: the ends of the slider say it too. */
function depthWord(value: number, low: number, high: number): string {
  if (value <= low) {
    return 'Quick, misses more';
  }
  return value >= high ? 'Slow, finds more' : 'A good middle';
}

/** Checks for a newer version only when the button is pressed, so the app stays offline otherwise. */
function Updates() {
  const api = useApi();
  const [state, setState] = useState<
    { step: 'idle' } | { step: 'busy'; what: string } | { step: 'none' } | { step: 'installed' } | { step: 'found'; version: string } | { step: 'failed'; error: ApiError }
  >({ step: 'idle' });

  async function check() {
    setState({ step: 'busy', what: 'Checking…' });
    try {
      const info = await api.checkUpdate();
      setState(info.available ? { step: 'found', version: info.available } : { step: 'none' });
    } catch (thrown) {
      setState({ step: 'failed', error: toFailure(thrown).error });
    }
  }

  async function install() {
    setState({ step: 'busy', what: 'Downloading and installing…' });
    try {
      await api.installUpdate();
      setState({ step: 'installed' });
    } catch (thrown) {
      setState({ step: 'failed', error: toFailure(thrown).error });
    }
  }

  return (
    <>
      <div className="two">
        {state.step === 'found' ? (
          <button type="button" className="btn" onClick={install}>
            Install version {state.version} and restart
          </button>
        ) : (
          <button type="button" className="btn" onClick={check} disabled={state.step === 'busy'}>
            Check for updates
          </button>
        )}
        <Link className="btn" to="/about" aria-label="About, licences and source code">
          About
        </Link>
      </div>
      <div className="updates">
        {state.step === 'busy' && <p role="status">{state.what}</p>}
        {state.step === 'none' && (
          <p role="status" className="good">
            You have the newest version.
          </p>
        )}
        {state.step === 'installed' && <p role="status">The update is installed. The app restarts now; if it does not, close it and open it again.</p>}
        {state.step === 'found' && <p role="status">A newer version, {state.version}, is ready.</p>}
        {state.step === 'failed' && <Problem error={state.error} />}
      </div>
    </>
  );
}

/** A slider with its name, its number and the ends of the scale; the words say what the number means. */
function Slider({ id, name, value, min, max, onChange, help, low, high }: { id: string; name: string; value: number; min: number; max: number; onChange: (v: number) => void; help: string; low: number; high: number }) {
  const shown = Number.isNaN(value) ? min : Math.min(max, Math.max(min, value));
  return (
    <div className="sld">
      <div className="hd">
        <label htmlFor={id}>
          <b>{name}</b>
        </label>
        <span className="out" aria-hidden="true">
          {Number.isNaN(value) ? '' : value}
        </span>
      </div>
      <input id={id} type="range" min={min} max={max} step={1} value={shown} aria-describedby={`${id}-help`} style={{ '--v': `${String(((shown - min) / (max - min)) * 100)}%` } as CSSProperties} onChange={(e) => onChange(e.target.valueAsNumber)} />
      <div className="ends">
        <span>Quick</span>
        <span>{depthWord(value, low, high)}</span>
        <span>Thorough</span>
      </div>
      <p id={`${id}-help`} className="help">
        {help}
      </p>
    </div>
  );
}

function Form({ initial, info }: { initial: SettingsData; info: AppInfo }) {
  const api = useApi();
  const [form, setForm] = useState(initial);
  // what is saved: the Save button lights up only when the form differs from it
  const [kept, setKept] = useState(initial);
  const [problem, setProblem] = useState<ApiError | null>(null);
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const dirty = JSON.stringify(form) !== JSON.stringify(kept);

  // a theme picked here shows at once; leaving without saving puts the saved one back
  const savedTheme = useRef(initial.theme);
  useEffect(() => {
    applyTheme(form.theme);
  }, [form.theme]);
  useEffect(
    () => () => {
      applyTheme(savedTheme.current);
    },
    [],
  );

  const change = (patch: Partial<SettingsData>) => {
    setSaved(false);
    setForm((current) => ({ ...current, ...patch }));
  };
  const text = (key: 'lichess_username' | 'chesscom_username' | 'contact_email') => (e: { target: { value: string } }) => {
    change({ [key]: e.target.value });
  };

  async function submit(e: FormEvent) {
    e.preventDefault();
    const invalid = checkSettings(form);
    if (invalid) {
      setProblem({ code: 'invalid_settings', message: invalid });
      return;
    }
    if (!Number.isInteger(form.engine_depth) || form.engine_depth < MIN_DEPTH || form.engine_depth > MAX_DEPTH) {
      setProblem({ code: 'invalid_depth', message: `The engine depth is a number from ${String(MIN_DEPTH)} to ${String(MAX_DEPTH)}.` });
      return;
    }
    if (!Number.isInteger(form.move_map_depth) || form.move_map_depth < MIN_MAP_DEPTH || form.move_map_depth > MAX_MAP_DEPTH) {
      setProblem({ code: 'invalid_depth', message: `The move map depth is a number from ${String(MIN_MAP_DEPTH)} to ${String(MAX_MAP_DEPTH)}.` });
      return;
    }
    setProblem(null);
    setSaving(true);
    try {
      const stored = await api.saveSettings(form);
      setForm(stored);
      setKept(stored);
      savedTheme.current = stored.theme;
      setSaved(true);
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    } finally {
      setSaving(false);
    }
  }

  return (
    <form className="page" onSubmit={submit} noValidate>
      <div className="topline">
        <h1>Settings</h1>
        <div className="r">
          {saved && (
            <p className="saved good" role="status">
              Saved.
            </p>
          )}
          <button type="submit" className="btn save" disabled={saving || !dirty}>
            {saving ? 'Saving…' : 'Save settings'}
          </button>
        </div>
      </div>
      {problem && <Problem error={problem} />}
      <div className="sets">
        <section className="acct" aria-label="Your accounts">
          <h2>Your accounts</h2>
          <div className="fld">
            <label htmlFor="s-chesscom">Your Chess.com name</label>
            <input id="s-chesscom" type="text" autoComplete="off" spellCheck={false} placeholder="Leave it empty if you have none" value={form.chesscom_username} onChange={text('chesscom_username')} />
          </div>
          <div className="fld">
            <label htmlFor="s-lichess">Your Lichess name</label>
            <input id="s-lichess" type="text" autoComplete="off" spellCheck={false} placeholder="Leave it empty if you have none" value={form.lichess_username} onChange={text('lichess_username')} />
          </div>
          <div className="fld">
            <label htmlFor="s-email">Your email address</label>
            <input id="s-email" type="email" required autoComplete="email" placeholder="name@host.tld" value={form.contact_email} onChange={text('contact_email')} />
          </div>
        </section>
        <section aria-label="How long the engine thinks">
          <h2>How long the engine thinks</h2>
          <Slider
            id="s-depth"
            name="Engine depth"
            value={form.engine_depth}
            min={MIN_DEPTH}
            max={MAX_DEPTH}
            low={12}
            high={20}
            onChange={(v) => change({ engine_depth: v })}
            help={`How many moves ahead the engine looks, from ${String(MIN_DEPTH)} to ${String(MAX_DEPTH)}. Higher is slower and finds more. 16 is a good start.`}
          />
          <Slider
            id="s-map-depth"
            name="Move map depth"
            value={form.move_map_depth}
            min={MIN_MAP_DEPTH}
            max={MAX_MAP_DEPTH}
            low={9}
            high={14}
            onChange={(v) => change({ move_map_depth: v })}
            help={`How deep the engine looks when the move map scores every move of a position, from ${String(MIN_MAP_DEPTH)} to ${String(MAX_MAP_DEPTH)}. 12 takes a second or two a position; each step up is much slower.`}
          />
        </section>
        <section aria-label="What the engine analyses">
          <h2>What the engine analyses</h2>
          <div className="fld">
            <label htmlFor="s-analyse">Analyse on its own</label>
            <Choose id="s-analyse" label="Analyse on its own" value={String(form.analyse_newest)} choices={ANALYSE_CHOICES.map(([value, name]) => ({ value: String(value), name }))} onChoose={(value) => change({ analyse_newest: Number(value) })} />
            <small>The engine analyses this many of your newest games by itself after a fetch. Older games wait: open one and press Analyse this game, or press Analyse more on Games. 100 is a good start for a big account.</small>
          </div>
        </section>
        <section aria-label="What you see">
          <h2>What you see</h2>
          <Switch
            on={form.show_legal_moves}
            name="Show legal moves"
            about="A piece you click gets a dot on every square it can move to, a ring where it captures. The frame on the piece is always shown."
            onToggle={() => change({ show_legal_moves: !form.show_legal_moves })}
          />
          <div className="setline">
            <b style={{ fontWeight: 600 }} id="s-theme">
              Dark or light
            </b>
            <div className="pair" role="group" aria-labelledby="s-theme">
              {THEMES.map(([key, name]) => (
                <button key={key} type="button" aria-pressed={form.theme === key} onClick={() => change({ theme: key })}>
                  {name}
                </button>
              ))}
            </div>
          </div>
        </section>
        <Tablebases />
        <AboutMe />
        <section className="about" aria-label="Where things are">
          <div>
            <small>Version</small>
            <b>{info.version}</b>
            {info.build !== null && <small className="help">Build {info.build}</small>}
          </div>
          <div>
            <small>Data folder</small>
            <b data-tip={info.data_dir}>{info.data_dir}</b>
            <small className="help">Your games and settings live here. To use another folder, start the app with COACH_DATA_DIR set to it.</small>
          </div>
          <div>
            <small>Chess engine</small>
            <b data-tip={info.engine_path}>{info.engine_path}</b>
            {info.engine_problem ? (
              <small className="help" role="alert">
                {info.engine_problem}
              </small>
            ) : (
              <small className="help">Found and working.</small>
            )}
          </div>
          <Updates />
        </section>
      </div>
    </form>
  );
}

/** Names, engine depth, the theme, and where the app keeps its data. */
export function Settings() {
  const api = useApi();
  const [state, reload] = useLoad(async () => ({ settings: await api.getSettings(), info: await api.getAppInfo() }));
  if (state.status === 'loading') {
    return <Loading what="your settings" />;
  }
  if (state.status === 'error') {
    return <Problem error={state.error} onRetry={reload} />;
  }
  return <Form initial={state.data.settings} info={state.data.info} />;
}
