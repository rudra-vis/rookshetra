import { describe, expect, it } from 'vitest';
import { speedOf } from './clocks';

describe('the speed of a clock (Step 10bh)', () => {
  // the same table as the backend's test (crates/coach-core/tests/speed_bots.rs)
  it.each([
    ['60+0', 'bullet'],
    ['120+1', 'bullet'],
    ['179+0', 'bullet'],
    ['180+0', 'blitz'],
    ['60+3', 'blitz'],
    ['300+3', 'blitz'],
    ['600+0', 'rapid'],
    ['900+10', 'rapid'],
    ['1800+20', 'rapid'],
    ['3600+0', 'classical'],
    ['5400+30', 'classical'],
    ['unlimited', 'none'],
  ])('%s is %s', (control, speed) => {
    expect(speedOf(control)).toBe(speed);
  });
});
