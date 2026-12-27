import { type ChangeEvent, type ReactNode, useRef, useState } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type PgnImportResult, toFailure } from '../api/client';
import { Problem } from './Feedback';

/** The app refuses a bigger file too; checking here saves reading it. */
const MAX_BYTES = 5 * 1024 * 1024;

type State = { kind: 'idle' } | { kind: 'reading' } | { kind: 'done'; result: PgnImportResult } | { kind: 'failed'; error: ApiError };

/**
 * The text of a file the person picked. Older tools save PGN as Latin-1 (Windows-1252), where
 * "Müller" is not valid UTF-8: such a file is read as Windows-1252 instead of showing � marks.
 */
function readText(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const bytes = reader.result instanceof ArrayBuffer ? new Uint8Array(reader.result) : new Uint8Array();
      try {
        resolve(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
      } catch {
        resolve(new TextDecoder('windows-1252').decode(bytes));
      }
    };
    reader.onerror = () => reject(new Error('The file could not be read.'));
    reader.readAsArrayBuffer(file);
  });
}

/** "12 added, 3 already there, 1 could not be read", leaving out the parts that are 0. */
export function describeImport(r: PgnImportResult): string {
  return [
    `${r.added} added`,
    r.already_there > 0 ? `${r.already_there} already there` : null,
    r.failed.length > 0 ? `${r.failed.length} could not be read` : null,
  ]
    .filter((part) => part !== null)
    .join(', ');
}

/**
 * The pieces of "Import a PGN file" (Step 10ax): a button that opens the file dialog, and the
 * words about what happened with the file. Any file of games (a master game, a friend's, an old
 * one of yours) is saved as study games. They are reviewed like your own, and they never count in
 * your numbers. A screen puts the button where its design has it and the result under it.
 */
export function useImportFile(button: { className: string }): { button: ReactNode; result: ReactNode } {
  const api = useApi();
  const [state, setState] = useState<State>({ kind: 'idle' });
  const ref = useRef<HTMLInputElement>(null);

  async function pick(e: ChangeEvent<HTMLInputElement>) {
    const input = e.target;
    const file = input.files?.[0];
    if (!file) {
      return;
    }
    if (file.size > MAX_BYTES) {
      setState({
        kind: 'failed',
        error: {
          code: 'file_too_large',
          message: `This file is too big (${(file.size / 1024 / 1024).toFixed(1)} MB; the limit is 5 MB). Nothing was imported. Split it and import the parts one at a time.`,
        },
      });
      input.value = '';
      return;
    }
    setState({ kind: 'reading' });
    try {
      const result = await api.importPgnFile(await readText(file));
      setState({ kind: 'done', result });
    } catch (thrown) {
      setState({ kind: 'failed', error: toFailure(thrown).error });
    }
    // so the same file can be picked again
    input.value = '';
  }

  return {
    button: (
      <>
        <button type="button" className={button.className} disabled={state.kind === 'reading'} onClick={() => ref.current?.click()}>
          Import a PGN file
        </button>
        <input ref={ref} id="pgn-file" type="file" accept=".pgn" hidden aria-label="Import a PGN file" onChange={(e) => void pick(e)} />
      </>
    ),
    result: (
      <>
        {state.kind === 'reading' && <p role="status">Reading your file…</p>}
        {state.kind === 'failed' && <Problem error={state.error} />}
        {state.kind === 'done' && (
          <section className="result" aria-label="PGN file import result">
            <p>{describeImport(state.result)}</p>
            {state.result.failed.length > 0 && (
              <ul>
                {state.result.failed.map((f) => (
                  <li key={f.game}>
                    Game {f.game}: {f.reason}
                  </li>
                ))}
              </ul>
            )}
            {state.result.added + state.result.already_there > 0 && (
              <p>
                <Link className="btn quiet" to="/games?view=study">
                  See study games
                </Link>
              </p>
            )}
          </section>
        )}
      </>
    ),
  };
}

/** The "Study games" strip of the first page: its words, its button and what came of the file. */
export function ImportFile() {
  const imp = useImportFile({ className: 'btn' });
  return (
    <>
      <section className="strip" aria-labelledby="import-file-title">
        <span className="pic">
          <svg viewBox="0 0 40 40" aria-hidden="true">
            <use href="#pc-wb" />
          </svg>
        </span>
        <div>
          <h2 id="import-file-title">Study games</h2>
          <p>Have a game from a book, a friend or an old tournament? Open its PGN file to review it here. Study games never count in your progress.</p>
        </div>
        {imp.button}
      </section>
      <div className="import-result">{imp.result}</div>
    </>
  );
}
