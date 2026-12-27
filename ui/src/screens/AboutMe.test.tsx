import { fireEvent, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../api/fake';
import { renderApp } from '../test-utils';

const LINKS: [string, string][] = [
  ['Website', 'https://rudranilbhowmik.dev/'],
  ['GitHub', 'https://github.com/rudra-vis'],
  ['LinkedIn', 'https://www.linkedin.com/in/rudranil-bhowmik-a23057433/'],
  ['X', 'https://x.com/4rkh4ng31'],
  ['contact@rudranilbhowmik.dev', 'mailto:contact@rudranilbhowmik.dev'],
];

describe('About me (Step 10bu)', () => {
  it.each(['/about', '/settings'])('S10bu-1: %s has the card, and every button opens in the system browser', async (path) => {
    const client = new FakeClient();
    renderApp(client, path);
    const card = within(await screen.findByRole('region', { name: 'About me' }));
    expect(card.getByRole('heading', { name: 'About me' })).toBeInTheDocument();
    expect(card.getByText(/^I’m Rudranil Bhowmik/)).toHaveTextContent(
      'I’m Rudranil Bhowmik. I made Rookshetra: it finds the mistakes in your games, turns them into training, and builds bots that play like the people you meet. All of it runs on your own computer.',
    );
    expect(card.getByText(/^Rookshetra is free/)).toHaveTextContent('Rookshetra is free. To support it, star it on GitHub, tell a friend, or hire me.');
    expect(card.getByText(/^AI, apps/)).toHaveTextContent('AI, apps, DevOps, crypto, encryption, privacy tools: bring me the hard one. Anything but hacking. If it runs on a computer, I’ll take it on.');
    expect(card.getAllByRole('link').map((a) => [a.textContent, a.getAttribute('href')])).toEqual(LINKS);
    for (const [name, url] of LINKS) {
      // false: the click was caught, so the window does not leave the app
      expect(fireEvent.click(card.getByRole('link', { name }))).toBe(false);
      expect(client.calls).toContain(`openSiteLink:${url}`);
    }
  });

  it('S10bu-1: on About it is a card of its own, apart from the one on Rookshetra', async () => {
    renderApp(new FakeClient(), '/about');
    const app = await screen.findByRole('region', { name: 'What Rookshetra is' });
    expect(app).not.toHaveTextContent('I made Rookshetra');
    expect(app).not.toContainElement(screen.getByRole('region', { name: 'About me' }));
  });
});
