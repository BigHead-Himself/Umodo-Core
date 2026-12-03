# Umodo

**Umodo** ("universal modular open source", or "your modules") is a planned open-source desktop app for curating, navigating and automating everything on a computer: floating menus opened with hotkeys and hotstrings, bridges into other applications, and modules that gradually replace small single-purpose apps.

This repository is a placeholder: Umodo itself will be built later. Each module will live in its own folder at the top level:

| Folder | Module |
|---|---|
| `umodo_web/` | **Umodo Web**, the browser extension. It is a separate repository ([Umodo-Web](https://github.com/BigHead-Himself/Umodo-Web)) and is ignored here. |
| `apps/mindoo/` | **Mindoo**, an official (first-party) app with its own process, outside the core: tidydoo, markodoo and recodoo, your voice (and, for recodoo, your screen and actions) turned by Claude into text or a task. Installed by `apps/mindoo/install.ps1` in `%LOCALAPPDATA%\Umodo\Mindoo`; see its README. |
| `tracker/`, `menus/`, `hotkeys/`, `explorer/`, … | Desktop modules (not started) |

BigHead™ name and images © BigHead-Himself, all rights reserved.
