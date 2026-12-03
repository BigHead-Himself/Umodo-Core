// Launch the test Obsidian instance and time startup milestones.
// usage: node run_launch.mjs LABEL [timeoutSec]
import { spawn } from 'node:child_process';
const [label, timeoutSec = '600'] = process.argv.slice(2);
const PORT = 9333, UD = 'C:\\Users\\Anon\\.claude-b\\jobs\\504bc9b9\\tmp\\bench\\obs-ud';
const t0 = Date.now();
spawn('C:\\Program Files\\Obsidian\\Obsidian.exe', [`--user-data-dir=${UD}`, `--remote-debugging-port=${PORT}`], { detached: true, stdio: 'ignore' }).unref();
const ms = () => Date.now() - t0;
let page;
while (!page && ms() < 60000) {
  try { page = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find(t => t.type === 'page' && t.url.startsWith('app://')); } catch {}
  if (!page) await new Promise(r => setTimeout(r, 50));
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map(); const logs = [];
ws.onmessage = m => {
  const d = JSON.parse(m.data);
  if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); }
  else if (d.method === 'Runtime.consoleAPICalled') {
    const text = d.params.args.map(a => a.value ?? a.description ?? '').join(' ');
    if (/dataview|datacore|index/i.test(text)) logs.push(`${ms()}ms ${text.slice(0, 200)}`);
  }
};
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await send('Runtime.enable');
const probe = `(() => { try { const a = window.app; if (!a) return {};
  return { layout: a.workspace?.layoutReady, mc: Object.keys(a.metadataCache?.metadataCache || {}).length,
    dv: a.plugins?.plugins?.dataview?.index?.initialized, dc: a.plugins?.plugins?.datacore?.core?.initialized,
    dvOn: !!a.plugins?.plugins?.dataview, dcOn: !!a.plugins?.plugins?.datacore,
    heap: Math.round(performance.memory.usedJSHeapSize / 1e6) }; } catch (e) { return { err: String(e) }; } })()`;
const first = {}; let last = {}, mcStableSince = 0, prevMc = -1;
const timeline = [`${ms()}ms page target available`];
while (ms() < Number(timeoutSec) * 1000) {
  const r = await send('Runtime.evaluate', { expression: probe, returnByValue: true });
  const v = r.result?.result?.value || {};
  last = v;
  for (const k of ['layout', 'dv', 'dc']) if (v[k] && !first[k]) { first[k] = ms(); timeline.push(`${first[k]}ms ${k} ready (heap ${v.heap} MB, mc ${v.mc})`); }
  if (v.mc !== prevMc) { prevMc = v.mc; mcStableSince = ms(); }
  if (v.mc >= 10508 && !first.mcFull) { first.mcFull = ms(); timeline.push(`${first.mcFull}ms metadata cache holds all ${v.mc} md files`); }
  const needDv = v.dvOn && !first.dv, needDc = v.dcOn && !first.dc;
  if (first.layout && first.mcFull && !needDv && !needDc && ms() - mcStableSince > 3000) break;
  await new Promise(r => setTimeout(r, 100));
}
console.log(JSON.stringify({ label, timeline, last, logs }, null, 1));
ws.close();
process.exit(0);
