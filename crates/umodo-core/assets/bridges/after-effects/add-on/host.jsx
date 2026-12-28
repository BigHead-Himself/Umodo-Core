// What the bridge can see and do in After Effects. Everything goes back as JSON, which ExtendScript can't write itself.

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
        if (!umodoDoes.hasOwnProperty(what)) throw new Error("The bridge to After Effects doesn't know \"" + what + "\"");
        return umodoJson({ gives: umodoDoes[what](w) || {} });
    } catch (e) {
        return umodoJson({ problem: String(e.message || e) });
    }
}

function umodoComp() {
    var c = app.project.activeItem;
    if (!(c instanceof CompItem)) throw new Error("No composition is open");
    return c;
}

// Changes are one step back.
function umodoStep(name, f) {
    app.beginUndoGroup(name);
    try {
        return f();
    } finally {
        app.endUndoGroup();
    }
}

var umodoDoes = {
    "ping": function () {},
    "look": function () {
        var c = [], v = { project: app.project.file ? app.project.file.displayName : "" };
        var a = app.project.activeItem;
        if (a instanceof CompItem) {
            c.push("after-effects:comp");
            v.comp = a.name;
            v.time = a.time;
            var l = a.selectedLayers;
            if (l.length) {
                c.push("after-effects:layer");
                v.layer = l[0].name;
                if (l[0] instanceof TextLayer) c.push("after-effects:text-layer");
            }
            if (a.selectedProperties.length) c.push("after-effects:property");
        }
        return { contexts: c, variables: v };
    },
    "expression": function (w) {
        var l = umodoComp().selectedProperties, n = 0;
        umodoStep("Expression", function () {
            for (var i = 0; i < l.length; i++) if (l[i].canSetExpression) {
                l[i].expression = w.code;
                n++;
            }
        });
        if (!n) throw new Error("No property is selected that can have an expression");
        return { set: n };
    },
    "go-to": function (w) {
        umodoComp().time = Number(w.to);
    },
    "comps": function () {
        var l = [], now = app.project.activeItem;
        for (var i = 1; i <= app.project.numItems; i++) {
            var x = app.project.item(i);
            if (x instanceof CompItem) l.push({ name: x.name, active: x === now, seconds: x.duration });
        }
        return { comps: l };
    },
    "open-comp": function (w) {
        for (var i = 1; i <= app.project.numItems; i++) {
            var x = app.project.item(i);
            if (x instanceof CompItem && x.name === w.name) return void x.openInViewer();
        }
        throw new Error("There is no composition \"" + w.name + "\"");
    },
    "null": function () {
        var c = umodoComp(), l = c.selectedLayers;
        if (!l.length) throw new Error("No layer is selected");
        return umodoStep("Null", function () {
            var n = c.layers.addNull(), x = 0, y = 0;
            for (var i = 0; i < l.length; i++) {
                var p = l[i].transform.position.value;
                x += p[0] / l.length;
                y += p[1] / l.length;
            }
            n.transform.position.setValue([x, y]);
            for (i = 0; i < l.length; i++) if (!l[i].parent) l[i].parent = n;
            return { layer: n.name };
        });
    },
    "run-script": function (w) {
        return umodoStep("Script", function () { return { value: String(eval(w.code)) }; });
    }
};
