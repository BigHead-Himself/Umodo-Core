//! Which stretch of time is in sight, for everything that is shown by day, week, month or year.

use egui::Ui;
use jiff::civil::Date;
use metalcore::{Btn, Choice, Day, Drop, Metal};
use umodo_formats::time::Now;
use umodo_sdk::kit::{Period, Scale};

/// Today, back, on, the period in sight with a calendar, and the scales. True: something has changed.
pub fn strip(ui: &mut Ui, p: &mut Period, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) -> bool {
    let today = now.local().date();
    let before = *p;
    metalcore::row(ui, |ui| {
        let (a, b) = p.days();
        if ui.add(Btn::new("Today").tip("Go to today").on(a <= today && today < b)).clicked() {
            p.day = today;
        }
        if ui.add(Btn::new("").icon("chevron-left").tip("Previous").hot("Ctrl+Left")).clicked() {
            p.step(-1);
        }
        if ui.add(Btn::new("").icon("chevron-right").tip("Next").hot("Ctrl+Right")).clicked() {
            p.step(1);
        }
        let mut day = Some(p.day);
        if Day::new(&mut day, today).text(p.say(today)).tip("Go to another day").marked(marked).show(ui).changed() {
            p.day = day.unwrap_or(p.day);
        }
        more(ui);
        if scales.len() > 1 {
            // The scales stand at the end, in one button if there is no room.
            let wide = scales.len() as f32 * 58.0;
            let room = ui.available_width();
            if room > wide {
                ui.add_space(room - wide - 6.0);
                for s in scales {
                    if ui.hbtn(p.scale == *s, "", s.title(), &format!("Show a {}", s.name())).clicked() {
                        p.scale = *s;
                    }
                }
            } else {
                let mut n = scales.iter().position(|s| *s == p.scale);
                Drop::new(scales.iter().map(|s| Choice::new("", s.title()))).tip("How much is in sight").show(ui, &mut n);
                if let Some(n) = n {
                    p.scale = scales[n];
                }
            }
        }
    });
    before != *p
}
