import { test } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { gzipSync } from 'node:zlib';
import { createHash } from 'node:crypto';
import { download, references } from './check-assets.mjs';

async function serve(t, handler) {
  const server = http.createServer(handler);
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise(resolve => server.close(resolve)));
  return new URL(`http://127.0.0.1:${server.address().port}/main.js`);
}

test('a large gzip asset matches its decoded hash and wire length', async t => {
  const body = Buffer.from('export const message = "' + 'hello'.repeat(60_000) + '";');
  const wire = gzipSync(body);
  const hash = createHash('sha256').update(body).digest('hex');
  const url = await serve(t, (_, res) => {
    res.writeHead(200, { 'Content-Type': 'text/javascript', 'Content-Encoding': 'gzip', 'Content-Length': wire.length, ETag: `W/"${hash.slice(0, 32)}"` });
    res.end(wire);
  });
  assert.deepEqual((await download(url)).body, body);
});

test('a connection ending mid-file is a failure, never a successful check', async t => {
  const url = await serve(t, (_, res) => {
    res.writeHead(200, { 'Content-Type': 'text/javascript', 'Content-Length': 1000 });
    res.write('export const cut = ');
    setImmediate(() => res.socket.destroy());
  });
  await assert.rejects(download(url));
});

test('a complete HTTP response with corrupt gzip is rejected', async t => {
  const url = await serve(t, (_, res) => {
    res.writeHead(200, { 'Content-Type': 'text/javascript', 'Content-Encoding': 'gzip' });
    res.end(gzipSync('export default 1;').subarray(0, -8));
  });
  await assert.rejects(download(url));
});

test('HTML returned for a missing JavaScript chunk is rejected', async t => {
  const url = await serve(t, (_, res) => { res.writeHead(200, { 'Content-Type': 'text/html' }); res.end('<html></html>'); });
  await assert.rejects(download(url), /MIME/);
});

test('discovers mixed-case lazy chunk names and styles without leaving the origin', () => {
  const body = Buffer.from('import(`./chunk-C8-z59Ci.js`); "features/calendar.css"; "https://elsewhere.test/x.js"');
  assert.deepEqual(references(body, 'http://party.local/main.js'), ['http://party.local/chunk-C8-z59Ci.js', 'http://party.local/features/calendar.css']);
});

test('an absolute deadline reports a pre-response stall', async t => {
  const url = await serve(t, () => {});
  await assert.rejects(download(url, { signal: AbortSignal.timeout(100) }), error => {
    assert.equal(error.name, 'AbortError');
    assert.equal(error.transfer.phase, 'connecting');
    assert.equal(error.transfer.received, 0);
    return true;
  });
});

test('a partial body reports received and declared bytes', async t => {
  const url = await serve(t, (_, res) => {
    res.writeHead(200, { 'Content-Type': 'text/javascript', 'Content-Length': 100 });
    res.write('partial');
    setTimeout(() => res.destroy(), 50);
  });
  await assert.rejects(download(url), error => {
    assert.equal(error.transfer.phase, 'response');
    assert.equal(error.transfer.received, 7);
    assert.equal(error.transfer.expected, '100');
    return true;
  });
});
