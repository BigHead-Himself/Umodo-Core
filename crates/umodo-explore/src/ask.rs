//! "Ask AI": somebody says in their own words what they want, and gets a search, infos or a formula, all of which they could have
//! written themselves. The AI never does anything on its own: what it answers is put where it can be seen, changed and taken
//! back.

use crate::explorer::Explorer;
use umodo_sdk::explore::Shown;
use egui::Ui;
use metalcore::pop::Ended;
use metalcore::{Btn, Field, Metal, Pop, flow, th};
use serde_json::Value as Json;
use umodo_host::{Cx, ai};

/// What it is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum About {
    Search,
    Infos,
    Formula,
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
}

impl Prompt {
    pub fn new(about: About) -> Prompt {
        Prompt { about, text: String::new(), high: 88.0, fresh: true, asked: None, trouble: None, there: ai::find().is_some() }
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
        let mut send = false;
        let mut stop = false;
        let out = Pop::long(("ask-ai", ui.scope_id()), "bot", "Ask AI").at(Explorer::pop_at(ui.max_rect(), WIDE)).wide(WIDE).confirm(Some("Send")).can(p.there && !waits && !p.text.trim().is_empty()).show(ui.ctx(), |ui| {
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
                if ui.add_enabled(!p.text.trim().is_empty(), Btn::new("").icon("volume-2").big().tip("Read it aloud")).clicked() {
                    ai::speak(&p.text);
                }
                if waits {
                    metalcore::show::waits(ui, 20.0);
                    ui.ent("", "It thinks…");
                    stop = ui.add(Btn::new("Stop").icon("square").tip("Doesn't wait for the answer")).clicked();
                } else {
                    let tip = if p.there { "Sends it, with what the AI has to know about the things here: their types, their infos and how a search is written (Ctrl+Enter)" } else { "Claude Code isn't on this computer" };
                    send = ui.add_enabled(p.there && !p.text.trim().is_empty(), Btn::new("Send").icon("check").main().tip(tip)).clicked();
                }
            });
        });
        if send || out.ended == Some(Ended::Done) && !waits {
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
        if out.ended != Some(Ended::Left) {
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
