const M = window.__m;
const api = app.plugins.plugins.dataview.api;
const out = { queries: {}, render: {}, update: {} };
async function timeQ(name, fn) {
  const ts = []; let size;
  for (let i = 0; i < 3; i++) { const t = performance.now(); size = await fn(); ts.push(performance.now() - t); }
  ts.sort((a, b) => a - b); out.queries[name] = { medianMs: Math.round(ts[1]), firstMs: Math.round(ts[0]), size };
}
await timeQ('table #t00 rating>=3 sort due', async () => (await api.query('TABLE rating, status, due FROM #t00 WHERE rating >= 3 SORT due DESC')).value.values.length);
await timeQ('table all Notes sort name', async () => (await api.query('TABLE rating, status, due FROM "Notes" SORT file.name ASC')).value.values.length);
await timeQ('tasks #t01 open due<=2026-12-01', async () => { const r = await api.query('TASK FROM #t01 WHERE !completed AND due <= date(2026-12-01)'); return r.value.values.length; });
await timeQ('js pages Notes rating>=4', async () => api.pages('"Notes"').where(p => p.rating >= 4).length);
const rowsOf = sel => leaf => leaf.view.containerEl.querySelectorAll(sel).length;
const TR = rowsOf('.table-view-table tbody tr'), LI = rowsOf('li.task-list-item');
for (const [name, path, cnt] of [['t00 (≈1.7k rows)', 'Q/DV t00.md', TR], ['all (10k rows)', 'Q/DV all.md', TR], ['tasks t01', 'Q/DV tasks t01.md', LI]]) {
  const r = await M.openAndWait(path, cnt, 2000, 180000); out.render[name] = { ...r, leaf: undefined };
  if (name.startsWith('t00')) {
    const inT00 = app.vault.getMarkdownFiles().find(f => (app.metadataCache.getFileCache(f)?.frontmatter?.tags || []).includes('t00') && f.path.startsWith('Notes/'));
    const notT00 = app.vault.getMarkdownFiles().find(f => !(app.metadataCache.getFileCache(f)?.frontmatter?.tags || []).includes('t00') && f.path.startsWith('Notes/'));
    out.update['t00 view, edit a matching note'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(inT00, fm => { fm.rating = fm.rating === 9.5 ? 3.5 : 9.5; }), 2000);
    out.update['t00 view, edit an unrelated note'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(notT00, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
  }
  if (name.startsWith('all')) {
    const any = app.vault.getAbstractFileByPath('Notes/050/Note 05000.md');
    out.update['all view, edit one note'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(any, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
  }
  r.leaf.detach(); await M.sleep(1000);
}
return out;
