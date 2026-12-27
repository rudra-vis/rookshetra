import type { ReactNode } from 'react';

/**
 * The small part of Markdown the app's own pages use (Step 10al): headings, paragraphs, bullet
 * lists, tables with a `Table: name` line above them, **bold**, `code` and [links](url). No raw
 * HTML is ever read, so the text cannot add anything else to the page.
 */
export function Markdown({ text }: { text: string }) {
  return <>{blocks(text.split('\n')).map((block, i) => draw(block, i))}</>;
}

type Block =
  | { kind: 'heading'; level: 1 | 2 | 3; text: string }
  | { kind: 'paragraph'; text: string }
  | { kind: 'list'; items: string[] }
  | { kind: 'table'; name: string; rows: string[][] };

function cells(line: string): string[] {
  return line
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((cell) => cell.trim());
}

function blocks(lines: string[]): Block[] {
  const out: Block[] = [];
  let open: Block | null = null;
  let name = '';
  const close = () => {
    if (open) {
      out.push(open);
      open = null;
    }
  };
  for (const line of lines) {
    const heading = /^(#{1,3}) (.*)$/.exec(line);
    if (line.trim() === '') {
      close();
    } else if (heading) {
      close();
      out.push({ kind: 'heading', level: (heading[1]?.length ?? 1) as 1 | 2 | 3, text: heading[2] ?? '' });
    } else if (line.startsWith('Table: ')) {
      close();
      name = line.slice('Table: '.length);
    } else if (line.startsWith('|')) {
      if (open?.kind !== 'table') {
        close();
        open = { kind: 'table', name, rows: [] };
        name = '';
      }
      // the row of dashes only separates the header
      if (!/^\|[\s|:-]+\|$/.test(line)) {
        open.rows.push(cells(line));
      }
    } else if (line.startsWith('- ')) {
      if (open?.kind !== 'list') {
        close();
        open = { kind: 'list', items: [] };
      }
      open.items.push(line.slice(2));
    } else if (open?.kind === 'list' && line.startsWith('  ')) {
      open.items.push(`${open.items.pop() ?? ''} ${line.trim()}`);
    } else if (open?.kind === 'paragraph') {
      open.text += ` ${line.trim()}`;
    } else {
      close();
      open = { kind: 'paragraph', text: line.trim() };
    }
  }
  close();
  return out;
}

function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\([^)\s]+\))/).map((part, i) => {
    if (part.startsWith('**') && part.endsWith('**')) {
      return <strong key={i}>{part.slice(2, -2)}</strong>;
    }
    if (part.startsWith('`') && part.endsWith('`')) {
      return <code key={i}>{part.slice(1, -1)}</code>;
    }
    const link = /^\[([^\]]+)\]\(([^)\s]+)\)$/.exec(part);
    if (link) {
      // only web addresses become links; a path into the repository stays plain text
      const [, words, to] = link;
      return to?.startsWith('https://') ? (
        <a key={i} href={to}>
          {words}
        </a>
      ) : (
        words
      );
    }
    return part;
  });
}

function draw(block: Block, key: number): ReactNode {
  if (block.kind === 'heading') {
    const Tag = `h${block.level}` as const;
    return <Tag key={key}>{inline(block.text)}</Tag>;
  }
  if (block.kind === 'paragraph') {
    return <p key={key}>{inline(block.text)}</p>;
  }
  if (block.kind === 'list') {
    return (
      <ul key={key}>
        {block.items.map((item, i) => (
          <li key={i}>{inline(item)}</li>
        ))}
      </ul>
    );
  }
  const [head, ...body] = block.rows;
  return (
    // a wide table scrolls inside its box, never the page
    <div key={key} className="table-scroll" tabIndex={0} role="group" aria-label={`${block.name}, scrolls sideways`}>
      <table aria-label={block.name || undefined}>
        <thead>
          <tr>
            {head?.map((cell, i) => (
              <th key={i} scope="col">
                {inline(cell)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {body.map((row, r) => (
            <tr key={r}>
              {row.map((cell, i) => (
                <td key={i}>{inline(cell)}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
