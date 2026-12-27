import { useEffect, useMemo, useState } from 'react';
import type { ApiClient, LegalMove, MapMoveView, ReviewGrade } from '../api/client';
import { reachDots } from '../board/marks';
import { GRADE_NAME } from './grades';
import type { MapState } from './useMoveMap';

/** The squares a piece on `from` can go to, and for each the move a promotion would pick (the queen). */
function movesFrom(legal: LegalMove[], from: string): Map<string, LegalMove> {
  const out = new Map<string, LegalMove>();
  for (const m of legal) {
    if (m.uci.slice(0, 2) !== from) {
      continue;
    }
    const to = m.uci.slice(2, 4);
    const old = out.get(to);
    if (!old || m.uci.endsWith('q')) {
      out.set(to, m);
    }
  }
  return out;
}

export { reachDots };

/** True when a piece of the side to move stands on `square`. */
export function canMoveFrom(legal: LegalMove[], square: string): boolean {
  return legal.some((m) => m.uci.slice(0, 2) === square);
}

export interface MapTarget {
  square: string;
  grade: ReviewGrade;
  move: MapMoveView;
}

/**
 * The squares the clicked piece can reach, each with the grade its move would get. `played` is the
 * move that was really played from this position and the grade its chip shows: its square always
 * takes the chip's grade, because the game was graded at its own depth.
 */
export function mapTargets(
  legal: LegalMove[],
  from: string,
  map: MapState,
  played: { uci: string; grade: ReviewGrade | null } | null,
): MapTarget[] {
  if (map.status !== 'ready' && map.status !== 'cached') {
    return [];
  }
  const out: MapTarget[] = [];
  for (const [square, m] of movesFrom(legal, from)) {
    const scored = map.view.moves.find((x) => x.uci === m.uci);
    if (scored) {
      const grade = played && played.uci === m.uci && played.grade !== null ? played.grade : scored.grade;
      out.push({ square, grade, move: scored });
    }
  }
  return out;
}

/** The words under the board for the square the pointer is on. */
export function hoverText(target: MapTarget | undefined): string {
  if (!target) {
    return '';
  }
  const { move, grade } = target;
  // the backend writes the sentence; the name in front is the one the chip shows
  return `${move.san}: ${GRADE_NAME[grade]}. ${move.words}${move.fact ? ` ${move.fact}` : ''}`;
}

/** The legal moves of `fen`, read from the backend once the map is on. */
export function useLegal(api: ApiClient, fen: string, enabled: boolean): LegalMove[] {
  const [loaded, setLoaded] = useState<{ fen: string; moves: LegalMove[] } | null>(null);
  useEffect(() => {
    if (!enabled) {
      return undefined;
    }
    let current = true;
    api
      .legalMoves(fen)
      .then((moves) => current && setLoaded({ fen, moves }))
      .catch(() => current && setLoaded({ fen, moves: [] }));
    return () => {
      current = false;
    };
  }, [api, fen, enabled]);
  return useMemo(() => (enabled && loaded?.fen === fen ? loaded.moves : []), [enabled, loaded, fen]);
}
