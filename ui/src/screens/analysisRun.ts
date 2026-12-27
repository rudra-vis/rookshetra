import type { AnalysisProgress, ApiClient, GameReview } from '../api/client';

/**
 * "Analyse this game" goes on when its screen is left (Step 10bp). What runs is kept here while the app is
 * open, so coming back to the game shows how far it is and not a button that is refused.
 */
export interface AnalysisRun {
  /** `null` until the engine's first word. */
  progress: AnalysisProgress | null;
  /** The review once the game is analysed; it fails with the reason. */
  review: Promise<GameReview>;
  listeners: Set<(p: AnalysisProgress) => void>;
}

// one app has one client; a test brings its own, and so starts from nothing
const runs = new WeakMap<ApiClient, Map<number, AnalysisRun>>();

export function currentRun(api: ApiClient, gameId: number): AnalysisRun | undefined {
  return runs.get(api)?.get(gameId);
}

/** Starts the analysis of a game, or gives the one that runs. */
export function startRun(api: ApiClient, gameId: number): AnalysisRun {
  const running = currentRun(api, gameId);
  if (running) {
    return running;
  }
  const games = runs.get(api) ?? new Map<number, AnalysisRun>();
  runs.set(api, games);
  const listeners: AnalysisRun['listeners'] = new Set();
  const run: AnalysisRun = {
    progress: null,
    listeners,
    review: api
      .analyseGame(gameId, (p) => {
        run.progress = p;
        listeners.forEach((l) => l(p));
      })
      .then(() => api.reviewGame(gameId))
      .finally(() => games.delete(gameId)),
  };
  // when nobody is on the screen any more, a failure is not an unhandled one
  run.review.catch(() => undefined);
  games.set(gameId, run);
  return run;
}
