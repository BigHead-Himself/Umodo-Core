// The bridge between Obsidian and Umodo. It connects to Umodo on this computer, says which note is open and whether it is
// being edited, and does what Umodo asks for. Lines of JSON go both ways.
"use strict";

const { Plugin, MarkdownView, apiVersion } = require("obsidian");
const fs = require("fs");
const net = require("net");
const path = require("path");

module.exports = class UmodoBridge extends Plugin {
  async onload() {
    this.said = "";
    this.connect();
    this.registerInterval(window.setInterval(() => this.look(), 300));
    this.registerEvent(this.app.workspace.on("active-leaf-change", () => this.look()));
  }

  onunload() {
    this.ended = true;
    window.clearTimeout(this.again);
    if (this.link) this.link.destroy();
  }

  /** Where Umodo listens, and the word that has to be said first. */
  place() {
    try {
      const here = path.join(this.app.vault.adapter.getBasePath(), this.manifest.dir, "umodo-place.json");
      return JSON.parse(fs.readFileSync(JSON.parse(fs.readFileSync(here, "utf8")).file, "utf8"));
    } catch {
      return null;
    }
  }

  connect() {
    if (this.ended) return;
    const later = () => {
      this.link = null;
      if (!this.ended) this.again = window.setTimeout(() => this.connect(), 4000);
    };
    const p = this.place();
    if (!p) return later();
    const s = net.connect(p.port, "127.0.0.1", () => {
      s.write(JSON.stringify({ word: p.word, bridge: "obsidian", hello: { version: apiVersion, vault: this.app.vault.getName() } }) + "\n");
      this.link = s;
      this.said = "";
      this.look();
    });
    s.setEncoding("utf8");
    let rest = "";
    s.on("data", (d) => {
      const lines = (rest + d).split("\n");
      rest = lines.pop();
      for (const l of lines) this.hear(l);
    });
    s.on("error", () => {});
    s.on("close", later);
  }

  say(what) {
    if (this.link) this.link.write(JSON.stringify(what) + "\n");
  }

  look() {
    if (!this.link) return;
    const v = this.app.workspace.getActiveViewOfType(MarkdownView);
    const c = ["obsidian:vault/" + this.app.vault.getName()];
    if (v) {
      c.push("obsidian:note");
      if (v.getMode() === "preview") c.push("obsidian:reading");
      else if (v.editor && v.editor.hasFocus()) c.push("obsidian:editing");
    }
    const said = { contexts: c, variables: { vault: this.app.vault.getName(), note: v && v.file ? v.file.path : "" } };
    const s = JSON.stringify(said);
    // With several vaults open, the one in front speaks.
    if (s === this.said || !document.hasFocus()) return;
    this.said = s;
    this.say(said);
  }

  async hear(line) {
    let m;
    try {
      m = JSON.parse(line);
    } catch {
      return;
    }
    if (m.id === undefined) return;
    try {
      this.say({ id: m.id, gives: (await this.run(m.run, m.with || {})) || {} });
    } catch (e) {
      this.say({ id: m.id, problem: String((e && e.message) || e) });
    }
  }

  async run(what, w) {
    const { app } = this;
    const view = () => {
      const v = app.workspace.getActiveViewOfType(MarkdownView);
      if (!v) throw new Error("No note is open");
      return v;
    };
    switch (what) {
      case "ping":
        return {};
      case "open": {
        const f = app.metadataCache.getFirstLinkpathDest(w.note.replace(/\.md$/, ""), "") || app.vault.getAbstractFileByPath(w.note);
        if (!f) throw new Error(`There is no note "${w.note}"`);
        await app.workspace.getLeaf(w["new-tab"] ? "tab" : false).openFile(f);
        return { path: f.path };
      }
      case "new-note": {
        const p = w.title.endsWith(".md") ? w.title : w.title + ".md";
        const f = app.vault.getAbstractFileByPath(p) || (await app.vault.create(p, w.text || ""));
        await app.workspace.getLeaf(false).openFile(f);
        return { path: f.path };
      }
      case "insert":
        view().editor.replaceSelection(w.text);
        return {};
      case "command": {
        const all = Object.values(app.commands.commands);
        const c = all.find((c) => c.id === w.command) || all.find((c) => c.name.toLowerCase() === w.command.toLowerCase());
        if (!c) throw new Error(`There is no command "${w.command}"`);
        app.commands.executeCommandById(c.id);
        return {};
      }
      case "commands":
        return { commands: Object.values(app.commands.commands).map((c) => ({ id: c.id, name: c.name })) };
      case "read": {
        const v = view();
        return { text: w.selected ? v.editor.getSelection() : v.editor.getValue(), path: v.file ? v.file.path : "" };
      }
    }
    throw new Error(`The bridge to Obsidian doesn't know "${what}"`);
  }
};
