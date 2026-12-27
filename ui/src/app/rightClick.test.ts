import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { quietRightClick } from './rightClick';

let stop: () => void;

beforeEach(() => {
  document.body.innerHTML = '<a href="#/games/1"><b id="link">a game</b></a><p id="words">some words</p><img id="picture" alt=""><button id="button">Go</button><input id="find" type="search"><input id="tick" type="checkbox"><textarea id="note"></textarea><input id="off" disabled>';
  stop = quietRightClick(document);
});

afterEach(() => {
  stop();
  window.getSelection()?.removeAllRanges();
});

/** True when the web engine's own menu would open. */
const opens = (id: string, x = 5) => document.getElementById(id)?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x, clientY: 5 }));
const mark = (id: string) => window.getSelection()?.selectAllChildren(document.getElementById(id) as HTMLElement);

describe('right click in the app (Step 10br)', () => {
  it('S10br-1: opens nothing on a game, a button, a picture, a tick box or plain words', () => {
    expect(['link', 'button', 'picture', 'tick', 'words'].map(opens)).toEqual([false, false, false, false, false]);
  });

  it('S10br-1: a text box keeps cut, copy and paste', () => {
    expect(['find', 'note'].map(opens)).toEqual([true, true]);
  });

  it('S10br-1: marked words can be copied, but not from a link or beside them', () => {
    // jsdom draws nothing: the marked words stand from 0 to 40
    Range.prototype.getClientRects = () => [new DOMRect(0, 0, 40, 20)] as unknown as DOMRectList;
    mark('words');
    expect([opens('words'), opens('words', 200)]).toEqual([true, false]);
    // a marked link has "open in a new tab" in the same menu
    mark('link');
    expect(opens('link')).toBe(false);
  });

  it('S10br-1: is on until it is stopped', () => {
    stop();
    expect(opens('link')).toBe(true);
  });
});
