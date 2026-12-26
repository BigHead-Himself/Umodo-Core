# Umodo Core

**Umodo** ("universal modular open source", or "your modules") is a planned open-source desktop app for curating, navigating and automating everything on a computer: floating menus opened with hotkeys and hotstrings, bridges into other applications, and modules that gradually replace small single-purpose apps.

This repository is **Umodo Core**: the core, the core apps (they run as threads of the core) and the core services, at the prototype stage. Apps fall in three levels:

1. **Core apps**: the core itself and first-party apps running as its threads. Here.
2. **Main apps**: first-party apps with their own process and no privileges beyond a user app's, offered when Umodo is installed. Each in its own repository.
3. **User apps**: third-party apps with their own process, in their own repositories.

| Folder | What |
|---|---|
| `crates/` | The Rust workspace of the core prototype (`umodo-layout`, `umodo-shell`, `umodo-sdk`, `umodo-daemon`, `umodo-mock-app`) and the core services: **umodo-formats** (`crates/umodo-formats`), every file format of Umodo and the text of its searches: reading, checking, writing, histories; **seekore** (`crates/seekore`), an index of all files that finds them by name while one types, on Windows, Linux, Android, macOS and iOS; **umodex** (`crates/umodex`), items, what is said about them, links, and searches over all of it; **draw-core** (`crates/draw-core`), drawdoos as data for any app to read and write (versioned on its own, tags `draw-core-v<version>`). `STATUS.md`: the prototype's status. |
| `formats/` | The file formats: a page, a JSON Schema and examples for each. Start with its [README](formats/README.md). |
| `config/`, `doos/` | The prototype's settings (apps, keys, menu style, theme) and sample doos. |
| `tools/` | Explorations, benchmarks and research tests. |

The main apps and Umodo Web live in repositories of their own. On this PC they are checked out inside this folder, which ignores them:

| Folder | Repository |
|---|---|
| `apps/mindoo/` | [Umodo-Mindoo](https://github.com/BigHead-Himself/Umodo-Mindoo): **Mindoo**, tidydoo, markodoo and recodoo, your voice (and for recodoo your screen and actions) turned by Claude into text or a task. |
| `apps/drawdoo/` | [Umodo-Drawdoo](https://github.com/BigHead-Himself/Umodo-Drawdoo): **Drawdoo**, drawing and editing drawdoos by hand over the screen (on draw-core). |
| `umodo_web/` | [Umodo-Web](https://github.com/BigHead-Himself/Umodo-Web): **Umodo Web**, the browser extension. |
| `umobi/` | [Umobi-Core](https://github.com/BigHead-Himself/Umobi-Core): what only phones and tablets need (**Umobi**), for now the tests that its Alpha is built on. |

Until 2026-12-03 Mindoo (`apps/mindoo`) and Drawdoo (`crates/drawdoo`, `crates/drawdoo-core`) were in this repository, then called Umodo; their history went with them.

## Working on several apps at once

- In every repository `main` is the trunk: what is done is merged into it, and each checkout on this PC (`C:\WORKSPACE\UMOD`, `apps\<app>`) stays on `main`.
- Each piece of work gets a short branch from `main`, worked on in its own git worktree outside the checkout (`git worktree add %TEMP%\worktrees\<repo>-<branch> -b <branch> main`), so several sessions can change the same repository at the same time without switching each other's branch or mixing uncommitted files. When it is done: merge it into `main`, push, `git worktree remove`.
- Apps in different repositories don't share files, so work on different apps never conflicts. A change that spans repositories goes through a release: change and tag the core service (e.g. `draw-core-v0.2.0`), then move the app's pin to the new tag. While working on both, an app can point at a local checkout of the core service (`path = ...`) and pin the tag before it is merged.
- What runs is installed, not run from a checkout: each app's install script builds it and copies it to `%LOCALAPPDATA%\Umodo\<App>`, so changing branches or removing a worktree never breaks a running app. Install from `main`.

BigHead™ name and images © BigHead-Himself, all rights reserved.
