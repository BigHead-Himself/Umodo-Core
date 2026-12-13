// Umodo probe, a KWin script for Plasma 6 (research, 2026-12-13).
// What Umodo's KDE adapter would do, minus the parts Umodo draws itself:
// - push every window activation to Umodo (context-sensitive hotkeys, Tracker);
// - answer a shortcut with the pointer position and the active window. The
//   shortcut has a key (Meta+Ctrl+U) for trying by hand, and Umodo can also
//   invoke it over D-Bus (org.kde.kglobalaccel, invokeShortcut) when its own
//   keyboard helper has seen a hotkey.
// Umodo is reached at the well-known name app.umodo.Probe ("ulp listen" or
// "ulp kwin-invoke" own it); when nobody owns it the calls just fail.

function info(w) {
    if (!w) {
        return null;
    }
    const g = w.frameGeometry;
    return {
        caption: w.caption,
        resourceClass: w.resourceClass,
        pid: w.pid,
        x: g.x,
        y: g.y,
        width: g.width,
        height: g.height
    };
}

function send(kind, value) {
    callDBus("app.umodo.Probe", "/probe", "app.umodo.Probe", "Report", kind + " " + JSON.stringify(value));
}

workspace.windowActivated.connect(function (w) {
    send("activated", info(w));
});

registerShortcut("UmodoProbeReport", "Umodo probe: report pointer and active window", "Meta+Ctrl+U", function () {
    const p = workspace.cursorPos;
    send("report", { cursor: { x: p.x, y: p.y }, active: info(workspace.activeWindow) });
});
