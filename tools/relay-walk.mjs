// Answers from outside, for real: the mailbox Worker (wrangler dev), the
// party server and the companion site in a browser, all on this PC with
// throwaway keys and data. Nothing reaches Cloudflare or a board.
//
//   make relay-walk          (needs npm ci in ui/ and in the mailbox)
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { configure } from './site-config.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const mailboxDir = process.env.MAILBOX ?? join(root, '../microcontroller/apps/mailbox');
const { chromium } = createRequire(join(root, 'ui/package.json'))('@playwright/test');
const [PARTY, SITE, DATA, MAILBOX] = ['http://127.0.0.1:8097', 'http://127.0.0.1:4309', 'http://127.0.0.1:4310', 'http://127.0.0.1:8791'];
const work = mkdtempSync(join(tmpdir(), 'party-relay-'));
const shots = join(root, 'ui/test-results/relay-walk');
mkdirSync(shots, { recursive: true });
const key = randomBytes(32).toString('hex');
const running = new Set();

function start(command, args, options) {
  const child = spawn(command, args, { stdio: ['ignore', 'pipe', 'pipe'], ...options });
  child.log = '';
  for (const s of [child.stdout, child.stderr]) s.on('data', (d) => (child.log += d));
  running.add(child);
  child.once('exit', () => running.delete(child));
  return child;
}
function stop(child) {
  if (process.platform === 'win32') spawnSync('taskkill', ['/F', '/T', '/PID', String(child.pid)]);
  else child.kill();
  running.delete(child);
}
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, check, ms = 60_000) {
  const end = Date.now() + ms;
  for (;;) {
    const value = await check().catch(() => undefined);
    if (value) return value;
    if (Date.now() > end) throw new Error(`Timed out: ${what}`);
    await pause(300);
  }
}

/** A signed-in browser's calls to the board. */
class Person {
  cookie = '';
  async call(method, path, body) {
    const r = await fetch(`${PARTY}/api/v1/${path}${path.includes('?') ? '&' : '?'}fmt=json`, {
      method,
      headers: { Cookie: this.cookie, Origin: PARTY, 'Content-Type': 'application/json', Accept: 'application/json' },
      ...(body !== undefined && { body: JSON.stringify(body) }),
    });
    this.cookie = r.headers.get('set-cookie')?.split(';')[0] ?? this.cookie;
    const text = await r.text();
    assert.ok(r.ok, `${method} ${path}: ${r.status} ${text}`);
    return text ? JSON.parse(text) : null;
  }
}

const exe = join(root, 'api/target/debug', process.platform === 'win32' ? 'party.exe' : 'party');
const startParty = async () => {
  const child = start(exe, [], { cwd: work, env: { ...process.env, PARTY_ADDR: '127.0.0.1:8097', PARTY_DATA: join(work, 'state') } });
  await until('party', async () => (await fetch(`${PARTY}/api/v1/status?fmt=json`)).ok);
  return child;
};

const published = {};
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json' };
// Another origin, as on GitHub Pages, which allows every site to read it.
const data = createServer((q, r) => {
  const file = published[new URL(q.url, DATA).pathname.slice('/party-data/'.length)];
  r.writeHead(file ? 200 : 404, { 'Content-Type': 'application/json', 'Access-Control-Allow-Origin': '*' }).end(JSON.stringify(file ?? {}));
});
const site = createServer((q, r) => {
  const path = normalize(decodeURIComponent(new URL(q.url, SITE).pathname)).replaceAll('\\', '/');
  try {
    const name = path.slice(1) || 'index.html';
    let body = readFileSync(join(root, 'ui/dist/companion/browser', name));
    if (name === 'index.html') body = configure(body.toString(), `${DATA}/party-data/`, MAILBOX);
    r.writeHead(200, { 'Content-Type': types[extname(name)] ?? 'application/octet-stream' }).end(body);
  } catch {
    r.writeHead(404).end();
  }
});

let browser;
let page;
const problems = [];
const step = (text) => console.log(`  ok  ${text}`);
try {
  writeFileSync(join(work, 'mailbox.env'), `BOX_KEYS='${JSON.stringify({ party: key })}'\nALLOWED_ORIGINS=${SITE}\n`);
  start(process.execPath, [
    join(mailboxDir, 'node_modules/wrangler/bin/wrangler.js'), 'dev', '--ip', '127.0.0.1', '--port', '8791',
    '--persist-to', join(work, 'mailbox'), '--env-file', join(work, 'mailbox.env'),
  ], { cwd: mailboxDir, env: { ...process.env, WRANGLER_SEND_METRICS: 'false', CI: 'true' } });
  await until('the mailbox', async () => (await fetch(`${MAILBOX}/health`)).ok, 90_000);
  await new Promise((r) => site.listen(4309, '127.0.0.1', r));
  await new Promise((r) => data.listen(4310, '127.0.0.1', r));
  let party = await startParty();

  const dad = new Person();
  const son = new Person();
  await dad.call('POST', 'setup', { display_name: 'Dad', email: '', pin: '4821', setup_code: '', invite: '' });
  const me = await son.call('POST', 'auth/signup', { display_name: 'Son', email: '', pin: '7315', setup_code: '', invite: '' });
  const group = await dad.call('POST', 'groups', { name: 'Neighbours', visibility: 'public', join: 'open' });
  await son.call('POST', `groups/${group.id}/join`, {});
  const soon = Math.floor(Date.now() / 1000) + 10 * 86_400;
  const picnic = (await dad.call('POST', `groups/${group.id}/events`, { title: 'Picnic', start: soon, visibility: 'public' })).event;
  const surprise = (await dad.call('POST', `groups/${group.id}/events`, { title: 'Surprise dinner', start: soon, visibility: 'invite-only', invitees: [me.id] })).event;
  for (const id of [me.id, group.id, picnic.id, surprise.id]) assert.ok(Number.isInteger(id) && id > 0, 'the board gave ids');
  await dad.call('PUT', 'admin/publish', { repo: 'ourparty/party-data', branch: 'main', token: '', site_url: 'https://ourparty.pages.dev/', every_minutes: 10 });
  await dad.call('PUT', 'admin/relay', { url: MAILBOX, box_name: 'party', key, poll_secs: 15 });
  published['data/manifest.json'] = { v: 1, generation: 1, created: Math.floor(Date.now() / 1000), instance: 'party', bot: '', public: [], relay: MAILBOX, relay_box: 'party' };
  published['data/public/groups.json'] = { groups: [{ id: group.id, slug: 'neighbours', name: 'Neighbours', about: '', kind: '', join: 'open', member_count: 2, hashtag: '' }] };
  published['data/public/events.json'] = { events: [{ id: picnic.id, group: group.id, title: 'Picnic', about: '', kind: 'generic', start: soon, end: soon + 7200, area: '', status: 'scheduled', going: 0, capacity: 0, series: 0 }] };
  published['data/public/people.json'] = { people: [] };
  const answer = async (event) => (await son.call('GET', `events/${event}`)).mine?.status ?? '';

  const link = (await son.call('POST', 'me/link', {})).personal_link;
  const personalKey = link.split('.').find((p) => /^[0-9a-f]{64}$/.test(p));
  assert.ok(personalKey && link.startsWith('https://ourparty.pages.dev/#/k/'), link);
  const local = link.replace('https://ourparty.pages.dev', SITE);

  browser = await chromium.launch();
  page = await browser.newPage({ viewport: { width: 390, height: 760 } });
  const sent = [];
  page.on('request', (q) => sent.push(`${q.url()} ${JSON.stringify(q.headers())} ${q.postData() ?? ''}`));
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
  page.on('pageerror', (e) => problems.push(String(e)));

  // A stranger sees the event and no buttons.
  await page.goto(`${SITE}/#/event/${picnic.id}`);
  await page.getByRole('heading', { name: 'Picnic' }).waitFor();
  await page.getByText('Open the link in your invitation').waitFor();
  assert.equal(await page.getByText('Are you coming?').count(), 0);
  step('a stranger can read a public event but not answer');

  await page.goto('about:blank');
  await page.goto(`${local}/${picnic.id}`);
  await page.getByText('Are you coming?').waitFor();
  assert.ok(!page.url().includes(personalKey), 'the key left the address bar');
  await page.getByRole('button', { name: 'Going' }).click();
  await page.getByText('Waiting for the house').waitFor();
  await page.screenshot({ path: join(shots, '1-sent.png') });
  await page.getByText("You're going.").waitFor({ timeout: 60_000 });
  assert.equal(await answer(picnic.id), 'going');
  await page.screenshot({ path: join(shots, '2-confirmed.png') });
  step('an answer from outside reached the board, and the page heard back');

  stop(party);
  await page.getByRole('button', { name: 'Maybe' }).click();
  await page.getByText('Waiting for the house').waitFor();
  await pause(2_000);
  party = await startParty();
  await page.getByText("You're down as a maybe.").waitFor({ timeout: 90_000 });
  assert.equal(await answer(picnic.id), 'maybe');
  step('an answer sent while the board was off waited for it');

  const saved = await page.evaluate(async () => [localStorage.length, sessionStorage.length, document.cookie.length, (await indexedDB.databases()).length]);
  assert.deepEqual(saved, [0, 0, 0, 0], 'nothing is saved in the browser');
  await page.reload();
  await page.getByText('Open the link in your invitation').waitFor();
  assert.equal(await page.getByText('Are you coming?').count(), 0);
  step('nothing was saved in the browser, and a reload forgets who you are');

  await page.goto('about:blank');
  await page.goto(`${local}/${picnic.id}`);
  await page.getByText("You're down as a maybe.").waitFor();
  step('opening the link again shows the earlier answer');

  await page.goto(`${SITE}/#/event/${surprise.id}`);
  await page.getByText("This one isn't public").waitFor();
  await page.getByRole('button', { name: "Can't make it" }).click();
  await page.getByText("You're not going.").waitFor({ timeout: 60_000 });
  assert.equal(await answer(surprise.id), 'no');
  assert.ok(!(await page.content()).includes('Surprise dinner'));
  await page.screenshot({ path: join(shots, '3-private.png') });
  step('an invited person answered a private event without its details leaking');

  assert.ok(!sent.some((s) => s.includes(personalKey)), 'the key was never sent anywhere');
  assert.ok(sent.some((s) => s.startsWith(MAILBOX)));
  step(`the personal key was in none of ${sent.length} requests`);

  await son.call('POST', 'me/link?rotate=1', {});
  await page.getByRole('button', { name: 'Going' }).click();
  await page.getByText('Your link has been replaced').waitFor({ timeout: 60_000 });
  await until('the mailbox to refuse the old link', async () => {
    const [, person, , generation, mac] = /k\/(\d+)\.([0-9a-f]+)\.(\d+)\.(.+)$/.exec(link);
    return (await fetch(`${MAILBOX}/v1/party/messages`, { headers: { Authorization: `Bearer ${person}.${generation}.${mac}` } })).status === 401;
  });
  assert.equal(await answer(surprise.id), 'no');
  step('a replaced link stopped working, on the board and at the mailbox');

  const expected = problems.filter((p) => !/401/.test(p));
  assert.deepEqual(expected, [], 'no errors in the browser console');
  console.log(`relay walk passed. Screenshots: ${shots}`);
} catch (e) {
  console.error(e);
  if (page) {
    console.error('page:', page.url().replace(/[0-9a-f]{64}/, '<key>'), problems, (await page.locator('body').innerText().catch(() => '')).slice(0, 600));
    await page.screenshot({ path: join(shots, 'failure.png') }).catch(() => {});
  }
  for (const c of running) console.error(`--- ${c.spawnfile}\n${c.log.split('\n').slice(-25).join('\n')}`);
  process.exitCode = 1;
} finally {
  await browser?.close();
  site.close();
  data.close();
  for (const c of [...running]) stop(c);
  await pause(500);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
}
