import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { FakeClient } from './fake';
import { ApiProvider, useApi } from './context';

function Probe() {
  useApi();
  return <p>has a client</p>;
}

describe('useApi', () => {
  it('gives a screen the client of its provider', () => {
    render(
      <ApiProvider client={new FakeClient()}>
        <Probe />
      </ApiProvider>,
    );
    expect(screen.getByText('has a client')).toBeInTheDocument();
  });

  it('refuses to work without a provider, with a message that says why', () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    expect(() => render(<Probe />)).toThrow('useApi needs an ApiProvider above it');
    quiet.mockRestore();
  });
});
