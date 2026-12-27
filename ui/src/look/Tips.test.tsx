// Step 10bm: the app's own hover bubble, and no system bubble anywhere.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';
import { afterEach, describe, expect, it } from 'vitest';
import { placeTip, Tips } from './Tips';

afterEach(cleanup);

const rest = (ms = 600) => act(() => new Promise((done) => setTimeout(done, ms)));
const bubble = () => screen.queryByRole('tooltip');

function Page() {
  return (
    <>
      <button type="button" data-tip="Back (Alt+Left)">
        back
      </button>
      <button type="button" data-tip="Forward (Alt+Right)">
        forward
      </button>
      <p>plain</p>
      <Tips />
    </>
  );
}

const over = (el: Element, x = 30) => fireEvent.mouseMove(el, { clientX: x, clientY: 30 });

describe('the hover bubble (Step 10bm)', () => {
  it('S10bm-11: comes after a short rest, moves at once to a neighbour, and leaves with the mouse', async () => {
    render(<Page />);
    over(screen.getByText('back'));
    expect(bubble()).toBeNull();
    await rest();
    expect(bubble()).toHaveTextContent('Back (Alt+Left)');
    expect(screen.getByText('back')).toHaveAttribute('aria-describedby', bubble()?.id);
    over(screen.getByText('forward'), 60);
    expect(bubble()).toHaveTextContent('Forward (Alt+Right)');
    expect(screen.getByText('back')).not.toHaveAttribute('aria-describedby');
    over(screen.getByText('plain'), 90);
    expect(bubble()).toBeNull();
  });

  it('S10bm-11: the keyboard focus shows it, and Esc takes it away', async () => {
    render(<Page />);
    fireEvent.keyDown(window, { key: 'Tab' });
    act(() => screen.getByText('back').focus());
    await rest(20);
    expect(bubble()).toHaveTextContent('Back (Alt+Left)');
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(bubble()).toBeNull();
  });

  it('S10bm-11: a press takes it away', async () => {
    render(<Page />);
    over(screen.getByText('back'));
    await rest();
    fireEvent.mouseDown(screen.getByText('back'));
    expect(bubble()).toBeNull();
  });

  it('S10bm-11: stands above its thing, below when there is no room, and never outside the window', () => {
    const size = { width: 100, height: 30 };
    const view = { width: 800, height: 600 };
    expect(placeTip({ left: 300, top: 200, right: 340, bottom: 230 }, size, view)).toEqual({ left: 270, top: 162 });
    expect(placeTip({ left: 0, top: 10, right: 40, bottom: 40 }, size, view)).toEqual({ left: 4, top: 48 });
    expect(placeTip({ left: 780, top: 580, right: 800, bottom: 600 }, size, view)).toEqual({ left: 696, top: 542 });
  });
});

/** Every place a system bubble could come from: `title=` on an element, an svg `<title>`, a script that sets one. */
function systemBubbles(path: string): string[] {
  const source = readFileSync(path, 'utf8');
  const file = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const found: string[] = [];
  const at = (node: ts.Node, what: string) => found.push(`${path.replace(/^.*\/src\//, '')}:${String(file.getLineAndCharacterOfPosition(node.getStart()).line + 1)} ${what}`);
  const visit = (node: ts.Node) => {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const tag = node.tagName.getText();
      if (/^[a-z]/.test(tag)) {
        if (tag === 'title') {
          at(node, '<title>');
        }
        for (const attr of node.attributes.properties) {
          if (ts.isJsxAttribute(attr) && attr.name.getText() === 'title') {
            at(node, `title= on <${tag}>`);
          }
        }
      }
    }
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && /\.title$/.test(node.left.getText()) && !/document\.title$/.test(node.left.getText())) {
      at(node, 'sets .title');
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  if (/setAttribute\(\s*['"]title['"]/.test(source)) {
    found.push(`${path} sets the title attribute`);
  }
  return found;
}

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) {
      return sources(path);
    }
    return /\.tsx?$/.test(e.name) && !/\.test\.tsx?$/.test(e.name) ? [path] : [];
  });
}

describe('no system bubble (Step 10bm)', () => {
  it('S10bm-11: the guard finds one when there is one', () => {
    expect(sources(join(__dirname, '..')).length).toBeGreaterThan(60);
  });

  it('S10bm-11: no screen uses one', () => {
    expect(sources(join(__dirname, '..')).flatMap(systemBubbles)).toEqual([]);
  });
});
