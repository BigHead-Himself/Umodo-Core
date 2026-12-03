# Umodo

**Umodo** ("universal modular open source", or "your modules") is a planned open-source desktop app for curating, navigating and automating everything on a computer: floating menus opened with hotkeys and hotstrings, bridges into other applications, and modules that gradually replace small single-purpose apps.

Umodo itself is at the prototype stage. What is here:

| Folder | What |
|---|---|
| `crates/` | The Rust workspace of the core prototype (`umodo-layout`, `umodo-shell`, `umodo-sdk`, `umodo-daemon`, `umodo-mock-app`) and of **Drawdoo** (`drawdoo`, `drawdoo-core`; installed by `tools/drawdoo-install.ps1` in `%LOCALAPPDATA%\Umodo\Drawdoo`). `STATUS.md`: the prototype's status. |
| `config/`, `doos/` | The prototype's settings (apps, keys, menu style, theme) and sample doos. |
| `tools/` | Explorations, benchmarks and install scripts. |
| `umodo_web/` | **Umodo Web**, the browser extension. It is a separate repository ([Umodo-Web](https://github.com/BigHead-Himself/Umodo-Web)) and is ignored here. |
| `apps/mindoo/` | **Mindoo**, an official (first-party) app with its own process, outside the core: tidydoo, markodoo and recodoo, your voice (and, for recodoo, your screen and actions) turned by Claude into text or a task. Installed by `apps/mindoo/install.ps1` in `%LOCALAPPDATA%\Umodo\Mindoo`; see its README. |
| `tracker/`, `menus/`, `hotkeys/`, `explorer/`, … | Desktop modules (not started) |

## Working on several apps at once

- `main` is the trunk: what is done is merged into it, and the checkout in `C:\WORKSPACE\UMOD` stays on `main`, so it
  always shows every app as it is.
- Each piece of work (an app, a feature, a fix) gets a short branch from `main`, named after the app
  (`mindoo-…`, `drawdoo-…`, `core-…`), worked on in its own git worktree outside the repository folder
  (`git worktree add %TEMP%\worktrees\UMOD-<branch> -b <branch> main`), so several sessions can change
  different apps at the same time without switching each other's branch or mixing uncommitted files. When it is
  done: merge it into `main` (`git merge` in the main checkout), push, `git worktree remove`.
- Each app lives in its own folder (`apps/<app>`, `crates/<app>`), so branches for different apps rarely touch the
  same files. Shared files (this README, `Cargo.lock`, `Cargo.toml`) are where merges can conflict: keep edits
  there small. An app with its own process can be a Cargo workspace of its own (as `apps/mindoo/rust`).
- What runs is installed, not run from a checkout: each app's install script builds it and copies it to
  `%LOCALAPPDATA%\Umodo\<App>`, so changing branches or removing a worktree never breaks a running app. Install
  from `main` (or from a branch while testing it, then again from `main` after the merge).

BigHead™ name and images © BigHead-Himself, all rights reserved.
