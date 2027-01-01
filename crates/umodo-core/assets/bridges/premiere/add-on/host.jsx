// What the bridge can see and do in Premiere Pro. Everything goes back as JSON, which ExtendScript can't write itself.

function umodoJson(v) {
    if (v === null || v === undefined) return "null";
    if (typeof v === "number") return isFinite(v) ? String(v) : "null";
    if (typeof v === "boolean") return String(v);
    if (typeof v === "string") {
        return '"' + v.replace(/[\\"]/g, "\\$&").replace(/\n/g, "\\n").replace(/\r/g, "\\n").replace(/\t/g, "\\t") + '"';
    }
    var l = [], i;
    if (v instanceof Array) {
        for (i = 0; i < v.length; i++) l.push(umodoJson(v[i]));
        return "[" + l.join(",") + "]";
    }
    for (i in v) if (v.hasOwnProperty(i)) l.push(umodoJson(String(i)) + ":" + umodoJson(v[i]));
    return "{" + l.join(",") + "}";
}

function umodoDo(what, w) {
    try {
        if (!umodoDoes.hasOwnProperty(what)) throw new Error("The bridge to Premiere Pro doesn't know \"" + what + "\"");
        return umodoJson({ gives: umodoDoes[what](w) || {} });
    } catch (e) {
        return umodoJson({ problem: String(e.message || e) });
    }
}

function umodoSequence() {
    var s = app.project && app.project.activeSequence;
    if (!s) throw new Error("No sequence is open");
    return s;
}

// Asks for values one after the other. A value that is a number at first stays one. False: somebody changed their mind.
function umodoAsk(asks, values) {
    for (var i = 0; i < asks.length; i++) {
        var a = asks[i], number = typeof a.value === "number";
        var v = prompt(a.title || a.name, a.value === undefined ? "" : String(a.value), "Umodo");
        if (v === null) return false;
        if (number) {
            v = String(v).replace(/^\s+|\s+$/g, "").replace(",", ".");
            if (v === "" || !isFinite(Number(v))) throw new Error((a.title || a.name) + ": \"" + v + "\" is no number");
            v = Number(v);
        }
        values[a.name] = v;
    }
    return true;
}

var umodoDoes = {
    "ping": function () {},
    "look": function () {
        var c = [], v = { project: app.project ? app.project.name : "" };
        var s = app.project && app.project.activeSequence;
        if (s) {
            c.push("premiere:sequence");
            v.sequence = s.name;
            var l = s.getSelection ? s.getSelection() : [];
            if (l && l.length) c.push("premiere:clip");
        }
        return { contexts: c, variables: v };
    },
    "marker": function (w) {
        var s = umodoSequence();
        var m = s.markers.createMarker(s.getPlayerPosition().seconds);
        if (w.name) m.name = w.name;
        if (w.text) m.comments = w.text;
    },
    "go-to": function (w) {
        umodoSequence().setPlayerPosition(String(Math.round(Number(w.to) * 254016000000)));
    },
    "sequences": function () {
        var l = [], q = app.project.sequences, now = app.project.activeSequence;
        for (var i = 0; i < q.numSequences; i++) l.push({ name: q[i].name, active: !!now && now.sequenceID === q[i].sequenceID });
        return { sequences: l };
    },
    "open-sequence": function (w) {
        var q = app.project.sequences;
        for (var i = 0; i < q.numSequences; i++) if (q[i].name === w.name) return void app.project.openSequence(q[i].sequenceID);
        throw new Error("There is no sequence \"" + w.name + "\"");
    },
    "picture": function (w) {
        app.enableQE();
        var s = qe.project.getActiveSequence();
        s.exportFramePNG(s.CTI.timecode, new File(w.to).fsName);
        return { file: w.to };
    },
    "run-script": function (w) {
        return { value: String(eval(w.code)) };
    },
    // The script runs where it lies, so that it finds the files beside it. What it changes among the globals is put back.
    "run-file": function (w) {
        var f = new File(w.file), values = w.values || {}, run = w["function"], all = $.global, set = {}, had = {}, k;
        if (!f.exists) throw new Error("There is no file " + w.file);
        if (!umodoAsk(w.asks || [], values)) return { stopped: true };
        for (k in w.globals || {}) set[k] = w.globals[k];
        if (run) set[run] = undefined;
        for (k in set) {
            had[k] = all[k];
            all[k] = set[k];
        }
        try {
            $.evalFile(f);
            if (!run) return {};
            if (typeof all[run] !== "function") throw new Error(w.file + " has no function " + run);
            all[run](values);
            return {};
        } catch (e) {
            throw new Error((e.message || e) + (e.line ? " (line " + e.line + ")" : ""));
        } finally {
            for (k in had) {
                all[k] = had[k];
                // Gone is not the same as undefined, but not every engine lets go of a global.
                if (had[k] === undefined) try { delete all[k]; } catch (ignored) {}
            }
        }
    }
};
