// The add-ons for Obsidian, Premiere Pro and After Effects, against programs that are only made up:
//   node --test crates/umodo-core/tests/bridges.mjs
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "../assets/bridges");
const require = createRequire(import.meta.url);

/** Umodo's end of a link: what was said, and a way to ask. */
async function umodo() {
  const said = [];
  const waits = new Map();
  let socket;
  let n = 0;
  const met = Promise.withResolvers();
  const server = net.createServer((s) => {
    socket = s;
    let rest = "";
    s.setEncoding("utf8");
    s.on("error", () => {});
    s.on("data", (d) => {
      const lines = (rest + d).split("\n");
      rest = lines.pop();
      for (const l of lines) {
        const m = JSON.parse(l);
        said.push(m);
        if (m.hello) met.resolve(m);
        if (m.id) waits.get(m.id)?.(m);
      }
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "umodo-bridge-"));
  fs.writeFileSync(path.join(folder, "bridges.json"), JSON.stringify({ port: server.address().port, word: "hello" }));
  fs.writeFileSync(path.join(folder, "umodo-place.json"), JSON.stringify({ file: path.join(folder, "bridges.json") }));
  return {
    said, folder, met: met.promise,
    tell: (m) => socket.write(JSON.stringify(m) + "\n"),
    ask: (run, w = {}) => new Promise((r) => { waits.set(++n, r); socket.write(JSON.stringify({ id: n, run, with: w }) + "\n"); }),
    end: () => { socket?.destroy(); server.close(); fs.rmSync(folder, { recursive: true, force: true }); },
  };
}

const soon = (f) => new Promise((yes, no) => {
  const until = Date.now() + 3000;
  const look = () => { const v = f(); if (v) yes(v); else if (Date.now() > until) no(new Error("It didn't happen")); else setTimeout(look, 20); };
  look();
});

test("Obsidian", async () => {
  const u = await umodo();
  class MarkdownView {
    constructor() { this.file = { path: "Kiln/Glazes.md" }; this.editor = { hasFocus: () => true, text: "Ash", replaceSelection(t) { this.text += t; }, getValue() { return this.text; }, getSelection: () => "As" }; }
    getMode() { return "source"; }
  }
  const view = new MarkdownView();
  const opened = [];
  const ran = [];
  const app = {
    vault: { adapter: { getBasePath: () => u.folder }, getName: () => "workshop", getAbstractFileByPath: () => null, create: async (p) => ({ path: p }) },
    workspace: { getActiveViewOfType: () => view, getLeaf: () => ({ openFile: async (f) => opened.push(f.path) }), on: () => ({}) },
    metadataCache: { getFirstLinkpathDest: (n) => (n === "Glazes" ? { path: "Kiln/Glazes.md" } : null) },
    commands: { commands: { a: { id: "app:go-back", name: "Navigate back" } }, executeCommandById: (i) => ran.push(i) },
  };
  class Plugin { constructor() { this.app = app; this.manifest = { dir: "." }; } registerInterval(i) { this.t = i; } registerEvent() {} }
  const module = { exports: {} };
  const need = (n) => (n === "obsidian" ? { Plugin, MarkdownView, apiVersion: "1.9.0" } : require(n));
  const window = { setInterval, setTimeout, clearTimeout };
  new Function("module", "require", "window", "document", fs.readFileSync(path.join(root, "obsidian/add-on/main.js"), "utf8"))(module, need, window, { hasFocus: () => true });
  const p = new module.exports();
  await p.onload();
  assert.equal((await u.met).word, "hello");
  const c = await soon(() => u.said.find((m) => m.contexts));
  assert.deepEqual(c.contexts, ["obsidian:vault/workshop", "obsidian:note", "obsidian:editing"]);
  assert.equal(c.variables.note, "Kiln/Glazes.md");
  assert.deepEqual((await u.ask("open", { note: "Glazes" })).gives, { path: "Kiln/Glazes.md" });
  assert.match((await u.ask("open", { note: "Nothing" })).problem, /no note/);
  await u.ask("insert", { text: " glaze" });
  assert.equal((await u.ask("read")).gives.text, "Ash glaze");
  await u.ask("command", { command: "navigate back" });
  assert.deepEqual(ran, ["app:go-back"]);
  assert.match((await u.ask("fly")).problem, /doesn't know "fly"/);
  p.onunload();
  clearInterval(p.t);
  u.end();
});

/** Loads one of the add-ons for Adobe's programs into a made-up program. */
async function adobe(name, globals) {
  const u = await umodo();
  const inside = vm.createContext({ ...globals });
  vm.runInContext(fs.readFileSync(path.join(root, name, "add-on/host.jsx"), "utf8"), inside);
  const window = {
    __adobe_cep__: {
      getSystemPath: () => "file:///" + encodeURI(u.folder.replace(/\\/g, "/").replace(/^\//, "")),
      getHostEnvironment: () => JSON.stringify({ appVersion: "26.0" }),
      evalScript: (s, then) => setTimeout(() => then(String(vm.runInContext(s, inside))), 1),
    },
  };
  const timers = [];
  // It would try to connect again for ever.
  const later = (f, t) => setTimeout(f, t).unref();
  new Function("window", "require", "setInterval", "setTimeout", fs.readFileSync(path.join(root, name, "add-on/bridge.js"), "utf8"))(window, require, (f, t) => timers.push(setInterval(f, t)), later);
  assert.equal((await u.met).hello.version, "26.0");
  return { u, end: () => { timers.forEach(clearInterval); u.end(); } };
}

test("Premiere Pro", async () => {
  const marks = [];
  const s = { name: "Harbor \"cut 3\"", sequenceID: "1", getPlayerPosition: () => ({ seconds: 4.5 }), markers: { createMarker: (at) => { const m = { at }; marks.push(m); return m; } }, getSelection: () => [{}] };
  const { u, end } = await adobe("premiere", { app: { project: { name: "Harbor", activeSequence: s, sequences: { numSequences: 1, 0: s } } } });
  u.tell({ front: true });
  const c = await soon(() => u.said.find((m) => m.contexts));
  assert.deepEqual(c.contexts, ["premiere:sequence", "premiere:clip"]);
  assert.equal(c.variables.sequence, "Harbor \"cut 3\"");
  await u.ask("marker", { name: "Gulls", text: "two\nlines" });
  assert.deepEqual(marks, [{ at: 4.5, name: "Gulls", comments: "two\nlines" }]);
  assert.deepEqual((await u.ask("sequences")).gives.sequences, [{ name: "Harbor \"cut 3\"", active: true }]);
  assert.equal((await u.ask("run-script", { code: "app.project.name + '!'" })).gives.value, "Harbor!");
  assert.match((await u.ask("open-sequence", { name: "x" })).problem, /no sequence "x"/);
  end();
});

test("After Effects", async () => {
  class CompItem {}
  class TextLayer {}
  const prop = { canSetExpression: true };
  const comp = Object.assign(new CompItem(), { name: "Title", time: 0, duration: 12, selectedLayers: [Object.assign(new TextLayer(), { name: "Words" })], selectedProperties: [prop] });
  const steps = [];
  const { u, end } = await adobe("after-effects", { CompItem, TextLayer, app: { project: { file: null, activeItem: comp, numItems: 1, item: () => comp }, beginUndoGroup: (n) => steps.push(n), endUndoGroup() {} } });
  u.tell({ front: true });
  const c = await soon(() => u.said.find((m) => m.contexts));
  assert.deepEqual(c.contexts, ["after-effects:comp", "after-effects:layer", "after-effects:text-layer", "after-effects:property"]);
  assert.deepEqual((await u.ask("expression", { code: "wiggle(2, 30)" })).gives, { set: 1 });
  assert.equal(prop.expression, "wiggle(2, 30)");
  assert.deepEqual(steps, ["Expression"]);
  await u.ask("go-to", { to: 3 });
  assert.equal(comp.time, 3);
  assert.deepEqual((await u.ask("comps")).gives.comps, [{ name: "Title", active: true, seconds: 12 }]);
  assert.match((await u.ask("run-script", { code: "nothing.at.all" })).problem, /nothing/);
  end();
});
