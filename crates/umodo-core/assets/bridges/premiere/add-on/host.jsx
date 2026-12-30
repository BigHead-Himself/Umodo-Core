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
    }
};
