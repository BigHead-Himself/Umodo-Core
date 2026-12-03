const M = window.__m;
const out = { render: {}, update: {}, scroll: {} };
const TR = leaf => Math.max(0, leaf.view.containerEl.querySelectorAll('.bases-tbody .bases-tr').length);
const count = leaf => leaf.view.containerEl.querySelector('.bases-toolbar-result-count')?.innerText;
for (const [name, path] of [['t00 (1,718 results)', 'Q/Base t00.base'], ['all (10,000 results)', 'Q/Base all.base']]) {
  const r = await M.openAndWait(path, TR, 2000, 120000); out.render[name] = { ...r, leaf: undefined, resultCount: count(r.leaf) };
  if (name.startsWith('t00')) {
    const firstName = r.leaf.view.containerEl.querySelector('.bases-tbody .bases-tr .bases-td')?.innerText?.trim();
    const f = app.metadataCache.getFirstLinkpathDest(firstName || '', '');
    const notT00 = app.vault.getMarkdownFiles().find(x => !(app.metadataCache.getFileCache(x)?.frontmatter?.tags || []).includes('t00') && x.path.startsWith('Notes/'));
    out.update['t00 view, edit the shown note'] = f ? await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(f, fm => { fm.status = fm.status === 'active' ? 'done' : 'active'; }), 2000) : 'no row';
    out.update['t00 view, edit an unrelated note'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(notT00, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
  }
  if (name.startsWith('all')) {
    const any = app.vault.getAbstractFileByPath('Notes/050/Note 05000.md');
    out.update['all view, edit one note (hidden field)'] = await M.changeAndWait(r.leaf, () => app.fileManager.processFrontMatter(any, fm => { fm.progress = (fm.progress + 1) % 100; }), 2000);
    // scroll the virtualised table from top to bottom in 40 steps
    const sc = [...r.leaf.view.containerEl.querySelectorAll('*')].find(e => e.scrollHeight > e.clientHeight + 1000);
    const t0 = performance.now(); const steps = 40; const frames = [];
    for (let i = 1; i <= steps && sc; i++) { const t = performance.now(); sc.scrollTop = (sc.scrollHeight - sc.clientHeight) * i / steps; await new Promise(res => requestAnimationFrame(() => requestAnimationFrame(res))); frames.push(performance.now() - t); }
    frames.sort((a, b) => a - b);
    out.scroll['all view, 40 jumps top to bottom'] = { found: !!sc, scrollHeight: sc?.scrollHeight, medianFrameMs: Math.round(frames[20]), worstFrameMs: Math.round(frames[frames.length - 1]), rowsInDom: TR(r.leaf), longTasks: M.longSince(t0) };
  }
}
return out;
