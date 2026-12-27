import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import type { ApiClient } from './api/client';
import { ApiProvider } from './api/context';
import { Shell } from './app/App';

/** Renders the whole app (frame, nav and the screen for `route`) around `client`. */
export function renderApp(client: ApiClient, route = '/') {
  return render(
    <ApiProvider client={client}>
      <MemoryRouter initialEntries={[route]}>
        <Shell />
      </MemoryRouter>
    </ApiProvider>,
  );
}

/** `base` with some methods replaced, for a test that needs one call to behave differently. */
export function withOverrides(base: ApiClient, patch: Partial<ApiClient>): ApiClient {
  // the copy reads everything it does not replace from `base` through the prototype chain
  return Object.assign(Object.create(base) as ApiClient, patch);
}

/** Opens one of the app's own drop-downs and picks a row of it (Step 10bj). */
export async function choose(label: string, name: string | RegExp): Promise<void> {
  await userEvent.click(screen.getByRole('combobox', { name: label }));
  await userEvent.click(within(screen.getByRole('listbox', { name: label })).getByRole('option', { name }));
}

/** Resign asks first (Step 10ax): the button of the game, then the one on the card that says "Resign this game?". */
export async function resign(): Promise<void> {
  await userEvent.click(screen.getByRole('button', { name: 'Resign' }));
  const ask = (await screen.findAllByRole('button', { name: 'Resign' })).find((b) => !(b as HTMLButtonElement).disabled);
  if (ask === undefined) {
    throw new Error('the card did not ask to resign');
  }
  await userEvent.click(ask);
}
