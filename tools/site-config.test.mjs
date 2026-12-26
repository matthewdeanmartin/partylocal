import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { configure } from './site-config.mjs';

const page = readFileSync(new URL('../ui/projects/companion/src/index.html', import.meta.url), 'utf8');

test('the page may connect to its data and mailbox only', () => {
  const html = configure(page, 'https://you.github.io/party-data/', 'https://mailbox.you.workers.dev/');
  assert.match(html, /name="party-data" content="https:\/\/you\.github\.io\/party-data\/"/);
  assert.match(html, /connect-src 'self' https:\/\/you\.github\.io https:\/\/mailbox\.you\.workers\.dev;/);
  assert.ok(!html.includes('*.workers.dev'));
});

test('without a mailbox, no mailbox is allowed', () => {
  assert.match(configure(page, 'https://you.github.io/party-data/'), /connect-src 'self' https:\/\/you\.github\.io;/);
});

test('an address that would break the page is refused', () => {
  assert.throws(() => configure(page, 'https://you.github.io/party-data'));
  assert.throws(() => configure(page, 'https://you.github.io/a"b/'));
});
