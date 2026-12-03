const M = window.__m;
const api = app.plugins.plugins.datacore.api;
const out = { queries: {}, render: {}, update: {} };
function timeQ(name, fn) {
  const ts = []; let size;
  for (let i = 0; i < 3; i++) { const t = performance.now(); size = fn(); ts.push(performance.now() - t); }
  ts.sort((a, b) => a - b); out.queries[name] = { medianMs: Math.round(ts[1] * 10) / 10, firstMs: Math.round(ts[0] * 10) / 10, size };
}
timeQ('@page #t00 rating>=3', () => api.query('@page and #t00 and rating >= 3').length);
timeQ('@page #t00 rating>=3 + sort due (js)', () => api.query('@page and #t00 and rating >= 3').sort((a, b) => String(b.value('due')).localeCompare(String(a.value('due')))).length);
timeQ('@page all Notes', () => api.query('@page and path("Notes")').length);
timeQ('@task open in #t01 pages', () => api.query('@task and $completed = false and childof(@page and #t01)').length);
timeQ('@page rating>=4 (no index on rating)', () => api.query('@page and rating >= 4').length);
const rowsOf = sel => leaf => leaf.view.containerEl.querySelectorAll(sel).length;
const TR = rowsOf('table.datacore-table tbody tr:not(.datacore-table-group-header)'), LI = rowsOf('li.datacore-list-item');
for (const [name, path, cnt] of [['t00 paged', 'Q/DC t00.md', TR], ['all paged', 'Q/DC all.md', TR], ['all unpaged (10k rows)', 'Q/DC all unpaged.md', TR], ['tasks t01 paged', 'Q/DC tasks t01.md', LI]]) {
  const r = await M.openAndWait(path, cnt, 2500, 240000); out.render[name] = { ...r, leaf: undefined };
  if (name === 't00 paged') {
    // edit the note shown in the first row (sorted by due desc) so the change is visible
    const firstLink = r.leaf.view.containerEl.querySelector('table.datacore-table tbody tr a.internal-link');
    const f = app.metadataCache.getFirstLinkpathDest(firstLink?.getAttribute('data-href') || '', '');
    const notT00 = app.vault.getMarkdownFiles().find(x => !(app.metadataCache.getFileCache(x)?.frontmatter?.tags || []).includes('t00') && x.path.startsWith('Notes/'));
    out.update['t00 view, edit the shown note'] = f ? await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(f, fm => { fm.status = fm.status === 'active' ? 'done' : 'active'; }), 2000) : 'no row link';
    out.update['t00 view, edit an unrelated note'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(notT00, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
  }
  if (name.startsWith('all unpaged')) {
    const any = app.vault.getAbstractFileByPath('Notes/050/Note 05000.md');
    out.update['all unpaged view, edit one note (hidden field)'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(any, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
  }
}
app.workspace.iterateAllLeaves(l => { const t = l.view?.getViewType?.(); if (t === 'markdown') l.detach(); });
return out;
