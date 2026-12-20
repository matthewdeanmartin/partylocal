// Read-only cold-load diagnostic: verify complete HTTP bodies, gzip integrity,
// framework content hashes and every referenced JS/CSS chunk (including lazy routes).
// Usage: node tools/check-assets.mjs http://party.local/
import http from 'node:http';
import https from 'node:https';
import { gunzipSync } from 'node:zlib';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';

export function download(url, options = {}) {
  return new Promise((resolve, reject) => {
    let phase = 'connecting';
    let received = 0;
    let expected;
    const fail = error => {
      error.transfer = { phase, received, expected };
      reject(error);
    };
    const request = (url.protocol === 'https:' ? https : http).get(url, {
      ...options,
      signal: options.signal ?? AbortSignal.timeout(60_000),
      headers: { 'Accept-Encoding': 'gzip', 'Cache-Control': 'no-cache' },
    }, response => {
      phase = 'response';
      expected = response.headers['content-length'];
      const chunks = [];
      response.on('data', chunk => { received += chunk.length; chunks.push(chunk); });
      response.on('error', fail);
      response.on('end', () => {
        try {
          if (response.statusCode !== 200) throw new Error(`HTTP ${response.statusCode}`);
          const wire = Buffer.concat(chunks);
          const length = response.headers['content-length'];
          if (!response.complete || (length !== undefined && wire.length !== Number(length))) {
            throw new Error(`Incomplete body: received ${wire.length}, declared ${length}`);
          }
          const body = response.headers['content-encoding'] === 'gzip' ? gunzipSync(wire) : wire;
          const hash = createHash('sha256').update(body).digest('hex');
          const etag = response.headers.etag;
          if (/^W\/"[a-f0-9]{32}"$/.test(etag ?? '') && etag !== `W/"${hash.slice(0, 32)}"`) {
            throw new Error('Content does not match the framework ETag');
          }
          const type = response.headers['content-type'] ?? '';
          if (url.pathname.endsWith('.js') && !/javascript/.test(type)) throw new Error(`Wrong JS MIME type: ${type}`);
          resolve({ body, wireBytes: wire.length, hash, type });
        } catch (error) { fail(error); }
      });
    });
    request.setTimeout(20_000, () => request.destroy(new Error('Download stalled')));
    request.on('socket', socket => {
      if (url.protocol !== 'https:') return;
      if (request.reusedSocket) phase = 'tls-connected';
      else socket.once('secureConnect', () => { phase = 'tls-connected'; });
    });
    request.on('error', fail);
  });
}

export function references(body, base) {
  const text = body.toString('utf8');
  const names = [...text.matchAll(/["'`]((?:\.\/)?(?:[\w-]+\/)*[\w-]+\.(?:js|css))["'`]/g)].map(match => match[1]);
  return [...new Set(names.map(name => new URL(name, base).href))];
}

export async function checkAssets(base) {
  const pending = [new URL(base).href];
  const seen = new Set();
  while (pending.length) {
    const address = pending.shift();
    if (seen.has(address)) continue;
    seen.add(address);
    if (seen.size > 200) throw new Error('Too many assets; check the target URL');
    const result = await download(new URL(address));
    console.log(`${new URL(address).pathname}: ${result.wireBytes} wire bytes, ${result.body.length} decoded, sha256 ${result.hash}`);
    if (/html|javascript/.test(result.type)) pending.push(...references(result.body, address));
  }
  return seen.size;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  checkAssets(process.argv[2] ?? 'http://party.local/').then(count => console.log(`Verified ${count} assets.`)).catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
