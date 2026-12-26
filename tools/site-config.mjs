// Tells a built companion site where its data and mailbox are, and lets the
// page connect to those two places and nowhere else.
//
//   node tools/site-config.mjs <built index.html> <data base URL> [mailbox URL]
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const once = (text, from, to) => {
  if (text.split(from).length !== 2) throw new Error(`The page should have ${JSON.stringify(from)} exactly once`);
  return text.replace(from, () => to);
};

export function configure(html, data, mailbox = '') {
  const base = new URL(data);
  if (!base.pathname.endsWith('/') || base.search || base.hash || /["'<>&;\s]/.test(data)) throw new Error('The data address must be a plain URL that ends with /');
  const allowed = [base.origin, ...(mailbox ? [new URL(mailbox).origin] : [])].join(' ');
  const out = once(html, 'content="../party-data/"', `content="${base.href}"`);
  return once(out, "connect-src 'self' https://*.workers.dev", `connect-src 'self' ${allowed}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [file, data, mailbox] = process.argv.slice(2);
  writeFileSync(file, configure(readFileSync(file, 'utf8'), data, mailbox));
  console.log(`site-config: data from ${data}, mailbox ${mailbox || 'none'}`);
}
