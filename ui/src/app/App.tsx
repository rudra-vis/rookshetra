import { useEffect } from 'react';
import { HashRouter, Link, Navigate, NavLink, Route, Routes, useLocation, useMatch, useSearchParams } from 'react-router';
import { toFailure, type ApiClient } from '../api/client';
import { ApiProvider, useApi } from '../api/context';
import { useSiteLinks } from '../api/links';
import { Icon, type IconName } from '../look/icons';
import { PieceSprite } from '../look/Sprite';
import { applyPart, applyTheme, partOf } from '../look/theme';
import { Tips } from '../look/Tips';
import '../look/look.css';
import { About } from '../screens/About';
import { Problem } from '../screens/Feedback';
import { Progress } from '../screens/Progress';
import { Explore } from '../screens/Explore';
import { Games } from '../screens/Games';
import { Numbers } from '../screens/Numbers';
import { ImportRunProvider } from '../screens/ImportRun';
import { Openings } from '../screens/Openings';
import { OpeningTreeScreen } from '../screens/OpeningTree';
import { LearnScreen } from '../screens/Learn';
import { OpeningDrillScreen } from '../screens/OpeningDrill';
import { Play } from '../screens/Play';
import { Practice } from '../screens/Practice';
import { Puzzles } from '../screens/Puzzles';
import { Review } from '../screens/Review';
import { Settings } from '../screens/Settings';
import { Welcome } from '../screens/Welcome';
import { forgetPlaces } from '../screens/pageSize';
import { fullScreenKey } from './fullScreen';
import { HistoryButtons, useScrollMemory } from './history';
import { SessionBar } from './SessionBar';

/** The places in the menu on the left, top to bottom; Settings sits at the bottom. */
const PLACES: { to: string; name: string; icon: IconName; end?: boolean }[] = [
  { to: '/', name: 'Today', icon: 'today', end: true },
  { to: '/games', name: 'Games', icon: 'games' },
  { to: '/play', name: 'Play', icon: 'play' },
  { to: '/puzzles', name: 'Puzzles', icon: 'puzzles' },
  { to: '/openings', name: 'Openings', icon: 'openings' },
  { to: '/dashboard', name: 'Progress', icon: 'progress' },
];

const whyNot = (thrown: unknown) => toFailure(thrown).error;

/** The frame around every screen: a skip link, the menu on the left, the screen. */
export function Shell() {
  useScrollMemory();
  const api = useApi();
  const linkFailed = useSiteLinks(api, whyNot);
  const { pathname } = useLocation();
  // the Explore window is a tool window: no menu, no Back and Forward (Step 10j)
  const exploring = useMatch('/explore') !== null;
  // the soft colour of the open place, and the theme chosen in Settings (the computer's until then)
  // the Explore window takes the colour of the place it was opened from (its address says which)
  const [query] = useSearchParams();
  const asked = query.get('part');
  useEffect(() => {
    applyPart(exploring ? (asked === 'play' ? 'play' : 'games') : partOf(pathname));
  }, [pathname, exploring, asked]);
  useEffect(() => {
    api
      .getSettings()
      .then((s) => applyTheme(s.theme))
      .catch(() => undefined);
  }, [api]);
  useEffect(() => fullScreenKey(window, () => void api.toggleFullScreen().catch(() => undefined)), [api]);
  if (exploring) {
    return (
      <>
        {/* the big piece in the card's corner is a <use href="#pc-..">: it needs the sprite here too */}
        <PieceSprite />
        <main id="main" className="explore-main">
          <Explore />
        </main>
      </>
    );
  }
  return (
    <div className="shell">
      <PieceSprite />
      <a className="skip" href="#main">
        Skip to the content
      </a>
      <nav className="rail" aria-label="Main">
        <HistoryButtons />
        <span className="brand">Rookshetra</span>
        {PLACES.map((p) => {
          const inside = (
            <>
              <Icon name={p.icon} className="" />
              {p.name}
            </>
          );
          // a lesson belongs to Openings, though its address does not start with it (Step 10br)
          return p.to === '/openings' && pathname.startsWith('/learn/') ? (
            <Link key={p.to} className="go" to={p.to} onClick={forgetPlaces} aria-current="page">
              {inside}
            </Link>
          ) : (
            <NavLink key={p.to} className="go" to={p.to} onClick={forgetPlaces} {...(p.end ? { end: true } : {})}>
              {inside}
            </NavLink>
          );
        })}
        <NavLink className="go last" to="/settings">
          <Icon name="settings" className="" />
          Settings
        </NavLink>
      </nav>
      <div className="stage-col">
        <SessionBar />
        <main id="main">
          {linkFailed && <Problem error={linkFailed} />}
          <ImportRunProvider>
            <Routes>
              <Route path="/" element={<Welcome />} />
              {/* the Import screen is gone: an old link opens Start */}
              <Route path="/import" element={<Navigate to="/" replace />} />
              <Route path="/games" element={<Games />} />
              <Route path="/games/:id" element={<Review />} />
              <Route path="/play" element={<Play />} />
              <Route path="/puzzles/:id?" element={<Puzzles />} />
              <Route path="/practice/:theme/:id?" element={<Practice />} />
              {/* the Due today tab is gone: an old link opens the puzzle hub */}
              <Route path="/due" element={<Navigate to="/puzzles" replace />} />
              <Route path="/openings" element={<Openings />} />
              <Route path="/openings/:family" element={<OpeningTreeScreen />} />
              <Route path="/drill/:id" element={<OpeningDrillScreen />} />
              <Route path="/learn/:id" element={<LearnScreen />} />
              <Route path="/dashboard" element={<Progress />} />
              <Route path="/settings" element={<Settings />} />
              <Route path="/about" element={<About />} />
              <Route path="/about/numbers" element={<Numbers />} />
              <Route path="*" element={<NotFound />} />
            </Routes>
          </ImportRunProvider>
        </main>
      </div>
    </div>
  );
}

function NotFound() {
  return (
    <section className="empty">
      <h1>Page not found</h1>
      <p>There is nothing at this address.</p>
      <NavLink className="button" to="/">
        Go to the start
      </NavLink>
    </section>
  );
}

/** The whole app: the client for every screen, and routes in the address after the `#`. */
export function App({ client }: { client: ApiClient }) {
  return (
    <ApiProvider client={client}>
      <HashRouter>
        <Shell />
        <Tips />
      </HashRouter>
    </ApiProvider>
  );
}
