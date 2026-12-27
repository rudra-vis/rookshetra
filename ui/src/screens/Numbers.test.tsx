import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../api/fake';
import { renderApp } from '../test-utils';
import text from '../../../docs/numbers-in-short.md?raw';
import { Markdown } from './markdown';

describe('How the numbers work (Step 10al)', () => {
  it('S10al-22: About opens it', async () => {
    renderApp(new FakeClient(), '/about');
    await userEvent.click(await screen.findByRole('link', { name: /^How the numbers work/ }));
    expect(await screen.findByRole('heading', { level: 1, name: 'How the numbers work' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 2, name: 'Can you trust them?' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'the long version on GitHub' })).toHaveAttribute(
      'href',
      'https://github.com/rudra-vis/rookshetra/blob/main/docs/how-the-numbers-work.md',
    );
    expect(screen.getByRole('link', { name: 'Back to About' })).toBeInTheDocument();
  });

  it('S10bu-5: it is short, and has none of the words of the build', () => {
    expect(text.split(/\s+/).length).toBeLessThan(600);
    expect(text).not.toMatch(/\bsteps? \d|\bS?10[a-z]{1,2}\b|oracle|seeded|in-sample|percentile|static exchange|half-moves deep|\btiers?\b|\bplies\b|`/i);
  });

  it('S10al-22: the text is drawn as headings, lists, tables, bold, code and links', () => {
    const text = [
      '# Title',
      '',
      'A **bold** word, `code` and a [link](https://example.org/a).',
      'Still the same paragraph.',
      '',
      '## Part',
      '',
      '- one',
      '- two',
      '  that goes on',
      '',
      'Table: Facts',
      '',
      '| Name | Value |',
      '| --- | --- |',
      '| a | 1 |',
    ].join('\n');
    const { container } = render(<Markdown text={text} />);
    expect(screen.getByRole('heading', { level: 1, name: 'Title' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 2, name: 'Part' })).toBeInTheDocument();
    expect(container.querySelector('p')).toHaveTextContent('A bold word, code and a link. Still the same paragraph.');
    expect(container.querySelector('strong')).toHaveTextContent('bold');
    expect(container.querySelector('code')).toHaveTextContent('code');
    expect(screen.getByRole('link', { name: 'link' })).toHaveAttribute('href', 'https://example.org/a');
    expect(screen.getAllByRole('listitem').map((li) => li.textContent)).toEqual(['one', 'two that goes on']);
    const table = screen.getByRole('table', { name: 'Facts' });
    expect(within(table).getAllByRole('columnheader').map((c) => c.textContent)).toEqual(['Name', 'Value']);
    expect(within(table).getAllByRole('cell').map((c) => c.textContent)).toEqual(['a', '1']);
  });
});
