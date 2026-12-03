// usage: node ev.mjs PORT "<js expression, or an async body containing 'return'>"  -> prints the JSON result
import { readFileSync } from 'node:fs';
const [port, exprArg] = process.argv.slice(2);
const expr = exprArg.startsWith('@') ? readFileSync(exprArg.slice(1), 'utf8') : exprArg;
const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = list.find(t => t.type === 'page' && t.url.startsWith('app://'));
if (!page) { console.log(JSON.stringify(list.map(t => [t.type, t.url]))); process.exit(2); }
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map();
ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); } };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
if (process.env.GC) { await send('HeapProfiler.enable'); await send('HeapProfiler.collectGarbage'); await send('HeapProfiler.collectGarbage'); }
const body = /\breturn\b/.test(expr) ? expr : `return (${expr});`;
const r = await send('Runtime.evaluate', { expression: `(async () => { ${body} })()`, awaitPromise: true, returnByValue: true, timeout: 900000 });
const res = r.result;
if (res?.exceptionDetails) console.log('EXCEPTION', JSON.stringify(res.exceptionDetails.exception?.description ?? res.exceptionDetails).slice(0, 2000));
else console.log(JSON.stringify(res?.result?.value ?? res?.result ?? r));
ws.close();
