//! "Ask AI": somebody says in their own words what they want, and gets a search, infos or a formula, all of which they could have
//! written themselves. The AI never does anything on its own: what it answers is put where it can be seen, changed and taken
//! back.

use crate::explorer::Explorer;
use umodo_sdk::explore::Shown;
use egui::{Shape, Stroke, Ui, vec2};
use metalcore::pop::Ended;
use metalcore::{Btn, Field, Metal, Pop, flow, th};
use serde_json::{Value as Json, json};
use std::f32::consts::TAU;
use umodo_host::{Cx, ai};

/// What it is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum About {
    Search,
    Infos,
    Formula,
}

/// The app that turns what is said into text.
const HEARS: &str = "mindoo";

/// What is said into the box. The app that hears it writes down in the core how far it is.
#[derive(Default)]
struct Mic {
    /// That app is there. None: nobody has looked yet.
    there: Option<bool>,
    /// What this time goes by. None: nobody speaks.
    of: Option<u64>,
    phase: String,
    level: f32,
    /// When something was last heard from the app.
    last: f64,
}

impl Mic {
    fn is_there(&mut self, cx: &Cx) -> bool {
        *self.there.get_or_insert_with(|| cx.call("apps", Json::Null).is_ok_and(|l| l.as_array().into_iter().flatten().any(|a| a["name"] == HEARS)))
    }

    /// Begins, or ends, so that what was said becomes text.
    fn press(&mut self, cx: &mut Cx, time: f64) {
        if self.of.is_some() {
            return cx.run(HEARS, "dictate", json!({"do": "send"}));
        }
        let n = cx.now().at as u64 ^ (time * 1e3) as u64;
        (self.of, self.phase, self.level, self.last) = (Some(n), "starts".into(), 0.0, time);
        cx.run(HEARS, "dictate", json!({"do": "start", "for": n}));
    }

    /// Nobody wants it any more.
    fn leave(&mut self, cx: &mut Cx) {
        if self.of.take().is_some() {
            cx.run(HEARS, "dictate", json!({"do": "cancel"}));
        }
    }

    /// Looks how far it is. Some: it has ended, with a text, or with why there is none.
    fn look(&mut self, cx: &Cx, ctx: &egui::Context) -> Option<Result<String, String>> {
        let n = self.of?;
        ctx.request_repaint_after_secs(0.08);
        let time = ctx.input(|i| i.time);
        let v = cx.call("dictation", Json::Null).unwrap_or_default();
        if v["for"].as_u64() != Some(n) {
            return (time - self.last > 8.0).then(|| {
                self.of = None;
                Err("Mindoo doesn't answer".into())
            });
        }
        (self.phase, self.level, self.last) = (v["phase"].as_str().unwrap_or("").into(), v["level"].as_f64().unwrap_or(0.0) as f32, time);
        let more = v["more"].as_str().unwrap_or("").to_string();
        let end = match self.phase.as_str() {
            "done" => Ok(more),
            "gone" => Err(more),
            _ => return None,
        };
        self.of = None;
        Some(end)
    }

    /// The button, with a ring around it that shows how loud it is.
    fn show(&self, ui: &mut Ui) -> bool {
        let t = th(ui);
        let on = self.of.is_some();
        let b = Btn::new("").icon("mic").big().tip(match self.phase.as_str() {
            _ if !on => "Say it instead of typing. It becomes text at the end of the box",
            "writes" => "What you have said becomes text",
            "starts" => "The microphone starts",
            _ => "You are heard. Click again when you have said it",
        });
        let r = ui.add_enabled(!on || self.phase != "writes", if on { b.on(true) } else { b });
        if on {
            let (c, far) = (r.rect.center(), r.rect.height() / 2.0 + 3.0);
            ui.painter().circle_stroke(c, far, Stroke::new(2.0, t.c.border_strong));
            let part = if self.phase == "records" { self.level.clamp(0.0, 1.0) * TAU } else { 0.0 };
            let all = (0..=48).map(|n| part * n as f32 / 48.0).map(|a| c + far * vec2(a.sin(), -a.cos()));
            ui.painter().add(Shape::line(all.collect(), Stroke::new(3.0, t.c.accent_light)));
        }
        r.clicked()
    }
}

/// The menu while it is open.
pub(crate) struct Prompt {
    pub about: About,
    text: String,
    /// How high the box is.
    high: f32,
    fresh: bool,
    asked: Option<ai::Asked>,
    /// Why there is no answer.
    trouble: Option<String>,
    there: bool,
    mic: Mic,
}

impl Prompt {
    pub fn new(about: About) -> Prompt {
        Prompt { about, text: String::new(), high: 88.0, fresh: true, asked: None, trouble: None, there: ai::find().is_some(), mic: Mic::default() }
    }

    /// It is closed.
    pub fn leave(mut self, cx: &mut Cx) {
        self.mic.leave(cx);
    }

    fn about(&self) -> &'static str {
        match self.about {
            About::Search => "Say what you are looking for, in your own words. The AI writes the search for you, with the type of things, the filters and the infos that fit, and puts it into the search bar. You can change it there, or take it back.",
            About::Infos => "Say what you want to know about these things. The AI picks the infos that tell it, and they are listed below, ready to be added.",
            About::Formula => "Say what is to be worked out for each thing, as \"how many megapixels\" or \"days since it was changed\". The AI writes the formula, and you add it.",
        }
    }
}

impl Explorer {
    pub(crate) fn ask_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut p) = self.prompt.take() else { return };
        const WIDE: f32 = 460.0;
        let waits = p.asked.is_some();
        let hears = p.mic.is_there(cx);
        match p.mic.look(cx, ui.ctx()) {
            Some(Ok(said)) => {
                let gap = if p.text.is_empty() || p.text.ends_with(char::is_whitespace) { "" } else { " " };
                p.text.push_str(&format!("{gap}{}", said.trim()));
                (p.fresh, p.trouble) = (true, None);
            }
            Some(Err(why)) => p.trouble = Some(why).filter(|w| !w.is_empty()),
            None => {}
        }
        let mut send = false;
        let mut stop = false;
        let mut speak = false;
        let out = Pop::long(("ask-ai", ui.scope_id()), "bot", "Ask AI").at(Explorer::pop_at(ui.max_rect(), WIDE)).wide(WIDE).confirm(Some("Send")).can(p.there && !waits && p.mic.of.is_none() && !p.text.trim().is_empty()).show(ui.ctx(), |ui| {
            let t = th(ui);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.md(p.about());
            if !p.there {
                ui.md("It needs Claude Code, which isn't on this computer. Once it is installed and signed in, this works without any settings.");
            }
            let w = ui.available_width();
            let f = Field::new(&mut p.text).faint("Your prompt here").wide(w).high(p.high).lines(3).focus(p.fresh).show(ui);
            p.fresh &= !f.has_focus();
            let e = flow::lower_edge(ui, ui.scope_id().with("edge"), f.response.rect);
            if e.dragged() {
                p.high = (p.high + e.drag_delta().y).clamp(t.row() * 2.0, 420.0);
            }
            if let Some(s) = &p.trouble {
                ui.add(egui::Label::new(egui::RichText::new(s).color(t.c.danger_text)).wrap());
            }
            flow::middle(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if hears && !waits {
                    speak = p.mic.show(ui);
                }
                if ui.add_enabled(!p.text.trim().is_empty(), Btn::new("").icon("volume-2").big().tip("Read it aloud")).clicked() {
                    ai::speak(&p.text);
                }
                if waits {
                    metalcore::show::waits(ui, 20.0);
                    ui.ent("", "It thinks…");
                    stop = ui.add(Btn::new("Stop").icon("square").tip("Doesn't wait for the answer")).clicked();
                } else {
                    let tip = if p.there { "Sends it, with what the AI has to know about the things here: their types, their infos and how a search is written (Ctrl+Enter)" } else { "Claude Code isn't on this computer" };
                    send = ui.add_enabled(p.there && p.mic.of.is_none() && !p.text.trim().is_empty(), Btn::new("Send").icon("check").main().tip(tip)).clicked();
                }
            });
        });
        if speak {
            p.trouble = None;
            p.mic.press(cx, ui.input(|i| i.time));
        }
        if send || out.ended == Some(Ended::Done) && !waits && p.mic.of.is_none() {
            p.trouble = None;
            let about = self.background(p.about, &cx.now());
            p.asked = Some(ai::ask(&about, p.text.trim(), cx.waker.clone()));
        }
        if stop {
            p.asked = None;
        }
        if let Some(r) = p.asked.as_ref().and_then(|a| a.answer()) {
            p.asked = None;
            match r.and_then(|s| self.answered(cx, p.about, &s)) {
                Ok(()) => return,
                Err(e) => p.trouble = Some(e),
            }
        }
        if out.ended == Some(Ended::Left) {
            p.mic.leave(cx);
        } else {
            self.prompt = Some(p);
        }
    }

    /// Puts an answer where it belongs.
    fn answered(&mut self, cx: &mut Cx, about: About, answer: &str) -> Result<(), String> {
        let s = ai::bare(answer);
        if let Some(why) = s.strip_prefix("NO:").or(answer.trim().strip_prefix("NO:")) {
            return Err(why.trim().to_string());
        }
        let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        if line.is_empty() {
            return Err("It gave no answer".into());
        }
        match about {
            About::Search => {
                self.note();
                let (kind, rest) = self.kind_in(&line);
                if let Some(k) = kind {
                    self.set_kind(&k);
                }
                self.ask.find = rest;
                self.note();
                self.did.push(crate::explorer::Did::Changed);
                cx.undo_toast("bot", "The search is in the search bar", "search-back", Json::Null);
            }
            About::Infos => {
                let l: Vec<String> = s.split(['\n', ';', ',']).map(|x| x.trim().trim_start_matches('-').trim().to_string()).filter(|x| !x.is_empty()).collect();
                self.chooser.offer(l);
            }
            About::Formula => {
                let f = line.trim_start_matches('=').trim().to_string();
                umodo_formats::formula::parse(&f).map_err(|_| format!("It wrote something that isn't a formula: {f}"))?;
                self.chooser.formula = f;
            }
        }
        Ok(())
    }

    /// The type of things that a search begins with, and the rest of it.
    fn kind_in(&self, s: &str) -> (Option<String>, String) {
        let Some(rest) = s.strip_prefix('@') else { return (None, s.into()) };
        let (k, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if self.source.kinds().iter().any(|x| x.name == k) { (Some(k.into()), rest.trim().into()) } else { (None, s.into()) }
    }

    /// What an AI has to know to answer for the things here.
    fn background(&mut self, about: About, now: &umodo_formats::time::Now) -> String {
        let kinds = self.source.kinds();
        let kind = self.ask.kind.clone();
        let infos = self.source.infos(&kind);
        let mut s = String::from(match about {
            About::Search => "You write searches for the Explorer of an app called Umodo. Somebody says in their own words what they look for. Answer with the search alone, in one line between ``` signs, and nothing else. Prefer the simplest search that finds it. If it can't be found this way, answer \"NO: \" and the reason in one short sentence.\n",
            About::Infos => "Somebody looks at a list of things in an app called Umodo and says what they want to know about them. Answer with the names of the infos that tell it, between ``` signs with ; between them, and nothing else. Use only names from the list below, or paths over linked things made of them. If there is none, answer \"NO: \" and the reason in one short sentence.\n",
            About::Formula => "You write formulas that work out a value from the infos of a thing in an app called Umodo. Answer with the formula alone, in one line between ``` signs, and nothing else. If it can't be worked out from the infos below, answer \"NO: \" and the reason in one short sentence.\n",
        });
        s.push_str(&format!("\nNow it is {}.\n", now.local().strftime("%Y-%m-%d %H:%M, a %A")));
        if about == About::Search {
            s.push_str("\nHow a search is written:\n\
                - Words with a space between them all have to fit: creative brief. ! in front turns one around: !draft. | with spaces means or: cat | dog. < > hold terms together: <cat | dog> !old. Quotes keep spaces: \"big cat\".\n\
                - A plain word is looked for in names. * and ? stand for any characters or one, and then the whole name has to fit: *.png.\n\
                - @type is a type of things, only at the beginning: @image. #tag is a tag: #work finds #work/2026 too.\n\
                - info:value is an info. Values: rating:4, rating:>=4, size:>100mb, size:10mb..1gb, ext:jpg;png (one of them), artist:\"Pink Floyd\", artist:\"\" (has none), artist:* (has one).\n\
                - Times: modified:today, yesterday, thisweek, lastweek, thismonth, last7days, last30days, thisyear, modified:2026-11, modified:>2026-11-05, modified:2026-01..2026-03.\n\
                - Infos of linked things: p.album.year:1965 (p a parent, c a child, s a sibling, r any link).\n\
                - =formula compares infos: =width>height.\n");
            s.push_str(&format!("\nTypes of things: {}\n", kinds.iter().map(|k| format!("{} ({})", k.name, k.title)).collect::<Vec<_>>().join(", ")));
            s.push_str(&format!("\nNow shown: {}{}\n", if kind.is_empty() { "all types".to_string() } else { format!("the type {kind}") }, if self.ask.find.trim().is_empty() { String::new() } else { format!(", with the search {}", self.ask.find.trim()) }));
        }
        if about == About::Formula {
            s.push_str("\nHow a formula is written: names are infos, those with spaces in square brackets: [birth year]. + - * / ^, mod, & joins texts, = != < <= > >=, and or not. Numbers may have a unit of size or time (5mb, 7d), 2026-07-15 is a date, texts stand in quotes. Functions:\n");
            for (name, least, most, text) in umodo_formats::formula::FUNCTIONS {
                s.push_str(&format!("- {name} ({least} to {most} values): {text}\n"));
            }
        }
        s.push_str("\nInfos of the things that are shown (name: title, what it is):\n- title: Name, text\n- folder: Folder, text\n");
        for k in infos.iter().take(120) {
            let what = match &k.shown {
                Shown::Text | Shown::Code => "text".to_string(),
                Shown::Number(u) if u.is_empty() => "number".into(),
                Shown::Number(u) => format!("number in {u}"),
                Shown::Size => "size in bytes".into(),
                Shown::Stars => "0 to 5 stars".into(),
                Shown::Tags => "tags".into(),
                Shown::Flag => "yes or no".into(),
                Shown::Time => "time".into(),
                Shown::Duration => "duration in seconds".into(),
                Shown::Keys => "keys of a hotkey".into(),
                Shown::Color => "color".into(),
                Shown::Progress => "part of 1".into(),
                Shown::Choice(l) => format!("one of {}", l.iter().take(20).map(|c| c.0.as_str()).collect::<Vec<_>>().join(", ")),
            };
            s.push_str(&format!("- {}: {}, {what}{}{}\n", k.name, k.title, if k.about.is_empty() { "" } else { ". " }, k.about));
        }
        let ties = self.source.ties(&kind);
        if !ties.is_empty() {
            s.push_str(&format!("\nLinked with: {}\n", ties.iter().map(|(r, k)| format!("{} ({})", k, r.word())).collect::<Vec<_>>().join(", ")));
        }
        s
    }
}
