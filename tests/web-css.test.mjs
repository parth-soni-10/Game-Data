import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');

function blockAfter(text, start) {
  const open = text.indexOf('{', start);
  assert.notEqual(open, -1, 'missing opening brace');
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === '{') depth += 1;
    else if (text[i] === '}') {
      depth -= 1;
      if (depth === 0) return text.slice(open + 1, i);
    }
  }
  assert.fail('unclosed block');
}

function rule(text, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = text.match(new RegExp(`(^|\\n)\\s*${escaped}\\s*\\{`));
  assert.ok(match, `missing rule ${selector}`);
  return blockAfter(text, match.index + match[0].lastIndexOf('{') - 1);
}

function mediaBlock(needle) {
  let index = 0;
  while ((index = css.indexOf('@media (min-width: 56rem)', index)) !== -1) {
    const body = blockAfter(css, index);
    if (body.includes(needle)) return body;
    index += 1;
  }
  assert.fail(`missing media block with ${needle}`);
}

function remPx(body, property) {
  const match = body.match(new RegExp(`${property}\\s*:\\s*([0-9.]+)rem`));
  assert.ok(match, `missing ${property}`);
  return Number(match[1]) * 16;
}

test('store labels are at least 12px at every width', () => {
  assert.ok(remPx(rule(css, '.game__source'), 'font-size') >= 12);
});

test('bar values are at least 12px on a phone', () => {
  assert.ok(remPx(rule(css, '.bar__value'), 'font-size') >= 12);
});

test('the desktop image wall aligns captions and keeps one row gap', () => {
  const desktop = mediaBlock('.shots__wall');
  const side = rule(desktop, '.shots__side');
  assert.match(side, /display:\s*flex/);
  assert.match(side, /flex-direction:\s*column/);
  assert.match(side, /gap:\s*2\.5rem/);
  const img = rule(desktop, '.shots__wall .shot img');
  assert.match(img, /aspect-ratio:\s*16\s*\/\s*10/);
  assert.match(img, /object-fit:\s*cover/);
});

test('the delete row action uses the error token in both themes', () => {
  const match = css.match(/\.game__action--danger:hover,\s*\.game__action--danger:focus-visible\s*\{([^}]*)\}/);
  assert.ok(match, 'missing danger hover rule');
  assert.match(match[1], /color:\s*var\(--error\)/);
  assert.doesNotMatch(match[1], /--danger|#a33a2b/);
});

test('long dashboard names can wrap inside their containers', () => {
  assert.match(rule(css, '.dash__who'), /overflow-wrap:\s*anywhere/);
  assert.match(rule(css, '.game__source'), /overflow-wrap:\s*anywhere/);
});

test('input and quiet-button borders use the control border token', () => {
  assert.match(css, /--line-control:\s*#7e846f/);
  assert.match(css, /--line-control:\s*#6e7563/);
  assert.match(rule(css, '.field__input'), /border:\s*1px solid var\(--line-control\)/);
  assert.match(rule(css, '.btn--quiet'), /border-color:\s*var\(--line-control\)/);
});
