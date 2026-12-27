import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { FakeClient } from '../api/fake';
import { App } from './App';
import { fullScreenKey } from './fullScreen';

describe('S10bs-7: F11', () => {
  it('asks for full screen once a press, not again while the key is held', () => {
    const toggle = vi.fn();
    const stop = fullScreenKey(window, toggle);
    const first = new KeyboardEvent('keydown', { key: 'F11', cancelable: true });
    window.dispatchEvent(first);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F11', repeat: true }));
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F10' }));
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F11', ctrlKey: true }));
    expect(toggle).toHaveBeenCalledTimes(1);
    expect(first.defaultPrevented).toBe(true);
    stop();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F11' }));
    expect(toggle).toHaveBeenCalledTimes(1);
  });

  it.each(['#/openings', '#/explore?fen=x'])('works at %s', async (address) => {
    window.location.hash = address;
    const client = new FakeClient();
    render(<App client={client} />);
    await screen.findByRole('main');
    fireEvent.keyDown(document.body, { key: 'F11' });
    expect(client.calls.filter((c) => c === 'toggleFullScreen')).toHaveLength(1);
  });
});
