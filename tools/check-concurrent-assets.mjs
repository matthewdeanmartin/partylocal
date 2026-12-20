// Read-only transport regression probe. NODE_EXTRA_CA_CERTS sets household trust.
// Usage: node tools/check-concurrent-assets.mjs https://ops.local/ [pinned IPv4]
import http from 'node:http';
import https from 'node:https';
import { download, references } from './check-assets.mjs';
const base = new URL(process.argv[2] ?? 'http://party.local/');
const ip = process.argv[3];
const lookup = ip ? (_host, options, callback) => options.all
  ? callback(null, [{ address: ip, family: 4 }]) : callback(null, ip, 4) : undefined;
const agentType = base.protocol === 'https:' ? https.Agent : http.Agent;
let failed = false;
const discover = new agentType({ keepAlive: false, lookup });
let asset;
try {
  const root = await download(base, { agent: discover });
  asset = references(root.body, base).find(url => /\/main-[^/]+\.js$/.test(url));
  if (!asset) throw new Error('No main JavaScript asset found');
} finally { discover.destroy(); }
for (const count of [1, 3, 6]) {
  const agent = new agentType({ keepAlive: true, maxSockets: count + 1, lookup });
  try {
    // Each round starts with fresh connections, then repeats with keep-alive.
    for (const reuse of [false, true]) {
      const urls = [...Array(count).fill(asset), new URL('/api/v1/sys?fmt=json', base).href];
      const results = await Promise.all(urls.map(async address => {
        const started = Date.now();
        try {
          const result = await download(new URL(address), { agent });
          const out = { path: new URL(address).pathname, ok: true, ms: Date.now() - started,
            bytes: result.wireBytes, hash: result.hash };
          if (out.path.endsWith('/sys')) {
            const sys = JSON.parse(result.body);
            out.system = { build: sys.build, net: sys.net, heap: sys.heap,
              wifi: { rssi: sys.wifi.rssi, disconnects: sys.wifi.disconnects } };
          }
          return out;
        } catch (error) {
          failed = true;
          return { path: new URL(address).pathname, ok: false, ms: Date.now() - started,
            error: error.message, ...error.transfer };
        }
      }));
      console.log(JSON.stringify({ count, reuse, results }));
    }
  } finally { agent.destroy(); }
}
process.exitCode = failed ? 1 : 0;
