// The sheets in reading order. The number of a sheet is its place in this list.
import { sheets as whole } from './part-whole.mjs';
import { sheets as inside } from './part-parts.mjs';
import { sheets as steps } from './part-steps.mjs';
import { sheets as engine } from './part-engine.mjs';
import { sheets as safety } from './part-safety.mjs';

export const parts = [
  { name: 'The whole app', sheets: whole },
  { name: 'The parts', sheets: inside },
  { name: 'Step by step', sheets: steps },
  { name: 'The play engine', sheets: engine },
  { name: 'Strength and safety', sheets: safety },
];
