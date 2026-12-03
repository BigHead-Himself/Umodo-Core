// Shared helpers injected into the page (defined on window.__m).
window.__m = (() => {
  const lt = [];
  try { new PerformanceObserver(l => { for (const e of l.getEntries()) lt.push({ t: e.startTime, d: e.duration }); }).observe({ type: 'longtask', buffered: false }); } catch (e) {}
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const longSince = t => { const xs = lt.filter(e => e.t + e.d >= t); return { n: xs.length, totalMs: Math.round(xs.reduce((a, e) => a + e.d, 0)), maxMs: Math.round(Math.max(0, ...xs.map(e => e.d))), mainThreadFreeAtMs: xs.length ? Math.round(Math.max(...xs.map(e => e.t + e.d)) - t) : 0 }; };
  // open a file in a fresh leaf, wait until `count()` stops changing for `quietMs`
  async function openAndWait(path, count, quietMs = 1500, maxMs = 120000) {
    app.workspace.iterateAllLeaves(l => { const t = l.view?.getViewType?.(); if (t === 'markdown' || t === 'bases') l.detach(); });
    await sleep(500);
    const t0 = performance.now();
    const leaf = app.workspace.getLeaf('tab');
    await leaf.openFile(app.vault.getAbstractFileByPath(path), { active: true });
    app.workspace.setActiveLeaf(leaf, { focus: true });
    let last = -1, lastChange = performance.now(), firstNonZero = null;
    while (performance.now() - t0 < maxMs) {
      const c = count(leaf);
      if (c > 0 && firstNonZero === null) firstNonZero = performance.now() - t0;
      if (c !== last) { last = c; lastChange = performance.now(); }
      if (c > 0 && performance.now() - lastChange > quietMs) break;
      await sleep(25);
    }
    return { leaf, firstRowsMs: Math.round(firstNonZero ?? -1), settledMs: Math.round(lastChange - t0), rows: last,
             domNodes: leaf.view.containerEl.querySelectorAll('*').length, longTasks: longSince(t0) };
  }
  // after a change, wait for DOM mutations in leaf to start and stop
  async function changeAndWait(leaf, doChange, quietMs = 1500, maxMs = 60000) {
    let muts = 0, firstMut = null, lastMut = null;
    const t0 = performance.now();
    const mo = new MutationObserver(r => { muts += r.length; const n = performance.now(); if (firstMut === null) firstMut = n; lastMut = n; });
    mo.observe(leaf.view.containerEl, { childList: true, subtree: true, characterData: true });
    await doChange();
    while (performance.now() - t0 < maxMs) { await sleep(50); if (lastMut && performance.now() - lastMut > quietMs) break; if (!lastMut && performance.now() - t0 > 15000) break; }
    mo.disconnect();
    return { firstUpdateMs: firstMut === null ? null : Math.round(firstMut - t0), lastUpdateMs: lastMut === null ? null : Math.round(lastMut - t0), mutationRecords: muts, longTasks: longSince(t0) };
  }
  return { sleep, longSince, openAndWait, changeAndWait, lt };
})();
