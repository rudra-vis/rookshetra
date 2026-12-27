import { useEffect, useRef, useState } from 'react';
import type { ClockView } from '../api/client';

/** The choices shown at once, then the rest under More (Step 10ad). Each is "seconds+increment". */
export const MAIN_CONTROLS = ['600+0', '1800+0', 'unlimited'] as const;
export const MORE_CONTROLS = [
  { name: 'Bullet', controls: ['60+0', '60+1', '120+1'] },
  { name: 'Blitz', controls: ['180+0', '180+2', '300+0', '300+3'] },
  { name: 'Rapid', controls: ['600+0', '600+5', '900+10', '1800+0', '1800+20'] },
  { name: 'Classical', controls: ['3600+0', '5400+30'] },
] as const;

const SPEED: Record<string, string> = { bullet: 'Bullet', blitz: 'Blitz', rapid: 'Rapid', classical: 'Classical', daily: 'Daily' };

/**
 * "Blitz 3+2", "Rapid", "3+2" or null, from what a game knows about its clock. The clock's own words
 * come from the app ("1800+0" in a file is "30+0" everywhere), so no screen writes them itself (Step 10bj).
 */
export function describeSpeed(game: { speed: string; clock: string | null }): string | null {
  const text = [SPEED[game.speed], game.clock].filter((part): part is string => typeof part === 'string' && part !== '').join(' ');
  return text === '' ? null : text;
}

/** "10 min", "30 min", "Unlimited", and "3+2" (minutes + seconds a move) for the rest. */
export function controlName(control: string, main = false): string {
  if (control === 'unlimited') {
    return 'Unlimited';
  }
  const [base = 0, increment = 0] = control.split('+').map(Number);
  return main && increment === 0 ? `${String(base / 60)} min` : `${String(base / 60)}+${String(increment)}`;
}

/** The speed of a control, as the backend counts it (`Speed::of`): base + 40 increments. "none" without a clock. */
export function speedOf(control: string): 'bullet' | 'blitz' | 'rapid' | 'classical' | 'none' {
  if (control === 'unlimited') {
    return 'none';
  }
  const [base = 0, increment = 0] = control.split('+').map(Number);
  const length = base + 40 * increment;
  return length < 180 ? 'bullet' : length < 600 ? 'blitz' : length < 3600 ? 'rapid' : 'classical';
}

/** "1:30:00", "29:59", "0:04.2": what a clock shows. */
export function formatClock(ms: number): string {
  const left = Math.max(0, ms);
  const secs = Math.floor(left / 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  if (secs >= 3600) {
    return `${String(Math.floor(secs / 3600))}:${two(Math.floor(secs / 60) % 60)}:${two(secs % 60)}`;
  }
  const tenths = left < 10_000 ? `.${String(Math.floor((left % 1000) / 100))}` : '';
  return `${String(Math.floor(secs / 60))}:${two(secs % 60)}${tenths}`;
}

/** Low time: under 20 seconds, or under a tenth of the starting time when that is less. */
export function isLow(ms: number, control: string): boolean {
  const base = Number(control.split('+')[0]) * 1000;
  return ms < Math.min(20_000, base / 10);
}

export interface ShownClock {
  white: number;
  black: number;
}

/**
 * The two times counting down on screen from what the backend last said (the backend owns the
 * clock). `handedTo` is the side whose time runs while his move is on its way to the backend.
 * `onZero` is called once when the running side reaches zero, so the screen can ask what happened.
 */
export function useCountdown(clock: ClockView | null, handedTo: 'white' | 'black' | null, onZero: () => void): ShownClock | null {
  const [ticked, setTicked] = useState<{ of: ClockView; handedTo: 'white' | 'black' | null; shown: ShownClock } | null>(null);
  // the times on screen now: where a handover starts from
  const latest = useRef<{ of: ClockView; shown: ShownClock } | null>(null);
  const zero = useRef(onZero);
  useEffect(() => {
    zero.current = onZero;
  });
  useEffect(() => {
    if (clock === null) {
      return undefined;
    }
    const base: ShownClock = latest.current?.of === clock ? latest.current.shown : { white: clock.white_ms, black: clock.black_ms };
    latest.current = { of: clock, shown: base };
    const running = clock.running === null ? null : (handedTo ?? (clock.running === 'black' ? 'black' : 'white'));
    if (running === null) {
      return undefined;
    }
    const started = performance.now();
    let told = false;
    const timer = window.setInterval(() => {
      const left = Math.max(0, base[running] - (performance.now() - started));
      const shown = { ...base, [running]: left };
      latest.current = { of: clock, shown };
      setTicked({ of: clock, handedTo, shown });
      if (left <= 0 && !told) {
        told = true;
        zero.current();
      }
    }, 100);
    return () => window.clearInterval(timer);
  }, [clock, handedTo]);
  if (clock === null) {
    return null;
  }
  return ticked !== null && ticked.of === clock && ticked.handedTo === handedTo ? ticked.shown : { white: clock.white_ms, black: clock.black_ms };
}
