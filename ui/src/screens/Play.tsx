import { useCallback, useEffect, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type HumanStatus, type PlayState, type PlaySuggestion, toFailure } from '../api/client';
import { Loading, Problem } from './Feedback';
import { LiveGame } from './PlayGame';
import { PlaySetup } from './PlaySetup';
import './play.css';
import { useLoad } from './useLoad';

type Color = 'white' | 'black' | 'random';

/** Play the engine (Step 10k): a new game panel, then the game with the help its level gives. */
export function Play() {
  const api = useApi();
  const [params, setParams] = useSearchParams();
  const fenParam = params.get('fen');
  const sideParam = params.get('color');
  // what the backend held when the screen opened; every change after that is kept here
  const [loaded, reload] = useLoad(async () => ({ game: await api.playState(), hint: await api.playSuggestion(), human: await api.humanStatus(), settings: await api.getSettings() }));
  const [newerEngine, setNewerEngine] = useState<string | null>(null);
  const [engineBusy, setEngineBusy] = useState(false);
  const [engineError, setEngineError] = useState<ApiError | null>(null);
  const [changed, setChanged] = useState<{ game: PlayState | null } | null>(null);
  const [newerHint, setNewerHint] = useState<PlaySuggestion | null>(null);
  const [newerHuman, setNewerHuman] = useState<HumanStatus | null>(null);
  const [failure, setFailure] = useState<ApiError | null>(null);
  const [savedId, setSavedId] = useState<number | null>(null);
  // each new game gets a screen of its own: nothing of the last one (hidden helpers, hints) stays
  const [turn, setTurn] = useState(0);
  const first = loaded.status === 'ready' ? loaded.data.game : null;
  const setGame = useCallback((game: PlayState | null) => setChanged({ game }), []);
  /** Changes the game held now (an answer that must not overwrite a newer state). */
  const updateGame = useCallback(
    (change: (game: PlayState) => PlayState) => {
      setChanged((old) => {
        const game = old === null ? first : old.game;
        return game === null ? old : { game: change(game) };
      });
    },
    [first],
  );
  // Play from here (Step 10aw): what was held when he arrived with a position is in the way
  // the box was drawn from what was held on arrival; a timed game's clock runs on behind it
  const [later, setLater] = useState<PlayState | null>(null);
  const inTheWay = fenParam !== null && changed === null ? (later ?? first) : null;
  const drillInTheWay = inTheWay !== null && inTheWay.drill !== null;
  // a drill counts nowhere and a finished one is already recorded: it is cleared without asking
  const clearDrill = useCallback(() => {
    api
      .playDiscard()
      .then(() => setGame(null))
      .catch((thrown: unknown) => setFailure(toFailure(thrown).error));
  }, [api, setGame]);
  useEffect(() => {
    if (drillInTheWay) {
      clearDrill();
    }
  }, [drillInTheWay, clearDrill]);
  // the position he came from is used once: with the game started, the address drops it
  const forgetPosition = useCallback(() => setParams({}, { replace: true }), [setParams]);
  // a new suggestion after a game ends (the last level used, and three wins in a row)
  const refresh = useCallback(() => {
    api
      .playSuggestion()
      .then(setNewerHint)
      .catch((thrown: unknown) => setFailure(toFailure(thrown).error));
  }, [api]);
  /** Saves which bot plays Easy, Mid and Best, then asks again for what depends on it (the lines and the note). */
  const chooseEngine = useCallback(
    (engine: string) => {
      setEngineBusy(true);
      setEngineError(null);
      api
        .getSettings()
        .then((settings) => api.saveSettings({ ...settings, human_engine: engine }))
        .then(async (saved) => {
          setNewerEngine(saved.human_engine);
          setNewerHuman(await api.humanStatus());
          setNewerHint(await api.playSuggestion());
        })
        .catch((thrown: unknown) => setEngineError(toFailure(thrown).error))
        .finally(() => setEngineBusy(false));
    },
    [api],
  );
  if (loaded.status === 'loading') {
    return <Loading what="your game" />;
  }
  if (loaded.status === 'error') {
    return <Problem error={loaded.error} onRetry={reload} />;
  }
  const suggestion = newerHint ?? loaded.data.hint;
  const human = newerHuman ?? loaded.data.human;
  const engine = newerEngine ?? loaded.data.settings.human_engine;
  const game = changed === null ? loaded.data.game : changed.game;
  const color: Color = sideParam === 'black' ? 'black' : sideParam === 'white' ? 'white' : 'random';

  if (drillInTheWay) {
    const retry = () => {
      setFailure(null);
      clearDrill();
    };
    return failure ? <Problem error={failure} onRetry={retry} /> : <Loading what="your game" />;
  }
  const from = fenParam === null ? null : { fen: fenParam, side: color === 'random' ? ('white' as const) : color, game: params.has('from') ? Number(params.get('from')) : null, ply: params.has('ply') ? Number(params.get('ply')) : null };
  const failed = (thrown: unknown) => setFailure(toFailure(thrown).error);
  const gone = () => {
    setFailure(null);
    setGame(null);
    refresh();
  };
  const begin = (call: () => Promise<PlayState>) => {
    setSavedId(null);
    setFailure(null);
    call()
      .then((state) => {
        setTurn((n) => n + 1);
        setGame(state);
        forgetPosition();
      })
      .catch(failed);
  };
  const setup = (held: PlayState | null) => (
    <PlaySetup
      suggestion={suggestion}
      human={human}
      onStatus={setNewerHuman}
      onRemade={refresh}
      from={from}
      openLine={params.has('line') ? { id: params.get('line') ?? '', name: params.get('name') ?? 'This opening', side: color } : null}
      held={
        held === null
          ? null
          : {
              game: held,
              error: failure,
              onBack: () => {
                api
                  .playState()
                  .then((now) => {
                    setGame(now);
                    forgetPosition();
                  })
                  .catch(failed);
              },
              onSave: () => {
                api
                  .playSave()
                  .then((id) => {
                    setSavedId(id);
                    gone();
                  })
                  .catch(failed);
              },
              onDiscard: () => {
                // a game that ended while the box was up is offered to be saved first
                api
                  .playState()
                  .then(async (now) => {
                    if (held.ended === null && now !== null && now.ended !== null) {
                      setLater(now);
                      return;
                    }
                    await api.playDiscard();
                    gone();
                  })
                  .catch(failed);
              },
            }
      }
      error={held === null ? failure : null}
      engine={engine}
      onEngine={chooseEngine}
      engineBusy={engineBusy}
      engineError={engineError}
      savedId={savedId}
      onStart={(start) => {
        // a position from a game keeps that game and ply with it (Step 10aw)
        const link = start.fen !== null && params.has('from') && params.has('ply') ? { from_game: Number(params.get('from')), from_ply: Number(params.get('ply')) } : {};
        begin(() => api.playNew({ ...start, ...link }));
      }}
      onDrill={(start) => begin(() => api.drillStart(start))}
    />
  );
  if (inTheWay !== null) {
    return setup(inTheWay);
  }
  if (game === null) {
    return setup(null);
  }

  return (
    <LiveGame
      key={turn}
      game={game}
      setGame={setGame}
      updateGame={updateGame}
      onAgain={(start) =>
        begin(() =>
          api.playDiscard().then(() =>
            api.drillStart(start).catch((thrown: unknown) => {
              gone();
              throw thrown;
            }),
          ),
        )
      }
      onGone={(saved) => {
        setSavedId(saved);
        setGame(null);
        refresh();
      }}
    />
  );
}
