// The bridge between Premiere Pro and Umodo. A page that nobody sees keeps the connection to Umodo on this computer, and
// lets host.jsx look and act in the program. Lines of JSON go both ways.
"use strict";

(function () {
  var need = typeof require === "function" ? require : window.cep_node.require;
  var fs = need("fs");
  var net = need("net");
  var path = need("path");
  var host = window.__adobe_cep__;
  var link = null;
  var said = "";
  var front = false;
  var looks = false;

  function here() {
    var p = host.getSystemPath("extension");
    p = decodeURIComponent(p.replace(/^file:\/+/, ""));
    return /^[A-Za-z]:/.test(p) ? p : "/" + p.replace(/^\/+/, "");
  }

  // Where Umodo listens, and the word that has to be said first.
  function place() {
    try {
      return JSON.parse(fs.readFileSync(JSON.parse(fs.readFileSync(path.join(here(), "umodo-place.json"), "utf8")).file, "utf8"));
    } catch (e) {
      return null;
    }
  }

  function say(what) {
    if (link) link.write(JSON.stringify(what) + "\n");
  }

  // JSON is also JavaScript, so what goes to the program needs no reading there.
  function ask(what, w, then) {
    host.evalScript("umodoDo(" + JSON.stringify(what) + "," + JSON.stringify(w || {}) + ")", function (r) {
      var v;
      try {
        v = JSON.parse(r);
      } catch (e) {
        v = { problem: String(r) };
      }
      then(v);
    });
  }

  function look() {
    // While a script runs, the program doesn't answer, and what was asked meanwhile would pile up.
    if (!link || !front || looks) return;
    looks = true;
    ask("look", {}, function (v) {
      looks = false;
      var s = JSON.stringify(v.gives || {});
      if (v.gives && s !== said) {
        said = s;
        say(v.gives);
      }
    });
  }

  function notify(text) {
    say({ does: { doo: "umodo:notify", with: { text: text } } });
  }

  // A script can take minutes, or ask something first. Umodo doesn't wait for it, and is told how it went.
  function runFile(id, w) {
    say({ id: id, gives: {} });
    ask("run-file", w, function (v) {
      if (v.problem) notify("Premiere Pro: " + v.problem);
      else if (w.done && !(v.gives && v.gives.stopped)) notify(w.done);
      look();
    });
  }

  function hear(line) {
    var m;
    try {
      m = JSON.parse(line);
    } catch (e) {
      return;
    }
    if (m.front !== undefined) {
      front = m.front;
      look();
    } else if (m.id !== undefined && m.run === "run-file") {
      runFile(m.id, m.with || {});
    } else if (m.id !== undefined) {
      ask(m.run, m.with, function (v) {
        v.id = m.id;
        say(v);
        look();
      });
    }
  }

  function connect() {
    var p = place();
    if (!p) return void setTimeout(connect, 4000);
    var s = net.connect(p.port, "127.0.0.1", function () {
      var v = JSON.parse(host.getHostEnvironment()).appVersion;
      s.write(JSON.stringify({ word: p.word, bridge: "premiere", hello: { version: v } }) + "\n");
      link = s;
      said = "";
    });
    var rest = "";
    s.setEncoding("utf8");
    s.on("data", function (d) {
      var lines = (rest + d).split("\n");
      rest = lines.pop();
      lines.forEach(hear);
    });
    s.on("error", function () {});
    s.on("close", function () {
      link = null;
      setTimeout(connect, 4000);
    });
  }

  connect();
  setInterval(look, 700);
})();
