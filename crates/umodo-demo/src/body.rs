//! What was eaten and lifted: foods and recipes with what is in them, meals, exercises, routines, and every set.

use crate::life::Log;
use crate::{Chance, DAY, HOUR, MINUTE};
use serde_json::{Map, Value, json};
use trakore::Rec;

const SECOND: i64 = 1_000_000;

/// Title, icon, muscles, load, sides that take turns, needs, reps, weight now, seconds for each repetition, pause.
type Exercise = (&'static str, &'static str, &'static [&'static str], i64, bool, &'static [&'static str], i64, f64, f64, i64);

const EXERCISES: &[Exercise] = &[
    ("Goblet squat", "dumbbell", &["Thighs", "Glutes", "Core"], 7, false, &["Dumbbells"], 12, 32.0, 3.4, 90),
    ("Bench press", "dumbbell", &["Chest", "Triceps", "Shoulders"], 7, false, &["Barbell", "Bench"], 10, 57.5, 3.1, 120),
    ("One-arm row", "dumbbell", &["Upper back", "Biceps"], 6, true, &["Dumbbells", "Bench"], 12, 26.0, 2.8, 60),
    ("Shoulder press", "dumbbell", &["Shoulders", "Triceps"], 6, false, &["Dumbbells"], 10, 18.0, 2.9, 90),
    ("Deadlift", "dumbbell", &["Lower back", "Glutes", "Thighs"], 9, false, &["Barbell"], 6, 95.0, 4.2, 150),
    ("Pull-up", "person-standing", &["Upper back", "Biceps"], 8, false, &["Bar"], 8, 0.0, 3.6, 120),
    ("Lunge", "footprints", &["Thighs", "Glutes"], 6, true, &["Dumbbells"], 12, 16.0, 2.6, 45),
    ("Biceps curl", "biceps-flexed", &["Biceps"], 3, false, &["Dumbbells"], 12, 12.5, 2.4, 60),
    ("Triceps dip", "biceps-flexed", &["Triceps", "Chest"], 5, false, &["Bench"], 14, 0.0, 2.3, 75),
    ("Calf raise", "footprints", &["Calves"], 3, false, &["Dumbbells"], 18, 32.0, 1.7, 45),
    ("Plank", "person-standing", &["Core"], 4, false, &[], 1, 0.0, 62.0, 60),
    ("Side plank", "person-standing", &["Core"], 4, true, &[], 1, 0.0, 41.0, 30),
];

/// Which exercises belong together, and how many sets each has.
const ROUTINES: &[(&str, &[(usize, usize)])] = &[
    ("Legs and core", &[(0, 4), (6, 3), (9, 3), (10, 2)]),
    ("Push", &[(1, 4), (3, 3), (8, 3), (11, 2)]),
    ("Pull", &[(4, 3), (5, 3), (2, 3), (7, 3)]),
];

/// Name, icon, unit, what the unit weighs, and what is in 100 grams: energy, protein, carbs, sugar, fiber, fat, saturated
/// fat, salt, calcium, iron, magnesium, potassium, vitamin C, vitamin B12, vitamin D.
type Food = (&'static str, &'static str, &'static str, f64, [f64; 15], &'static str);

pub const IN: [&str; 15] = ["energy", "protein", "carb", "sugar", "fiber", "lipid", "saturated", "salt", "calcium", "iron", "magnesium", "potassium", "vitamin-c", "vitamin-b12", "vitamin-d"];

const FOODS: &[Food] = &[
    ("Rolled oats", "wheat", "cup", 90.0, [372.0, 13.5, 58.7, 0.7, 10.0, 7.0, 1.3, 0.0, 43.0, 4.4, 130.0, 397.0, 0.0, 0.0, 0.0], ""),
    ("Milk, 1.5 %", "milk", "glass", 200.0, [47.0, 3.4, 4.9, 4.9, 0.0, 1.5, 1.0, 0.1, 118.0, 0.0, 12.0, 155.0, 1.0, 0.4, 0.0], "Quay Dairy"),
    ("Banana", "banana", "piece", 120.0, [89.0, 1.1, 20.2, 12.2, 2.6, 0.3, 0.1, 0.0, 5.0, 0.3, 27.0, 358.0, 8.7, 0.0, 0.0], ""),
    ("Apple", "apple", "piece", 180.0, [52.0, 0.3, 11.4, 10.4, 2.4, 0.2, 0.0, 0.0, 6.0, 0.1, 5.0, 107.0, 4.6, 0.0, 0.0], ""),
    ("Egg", "egg", "piece", 58.0, [143.0, 12.6, 0.7, 0.4, 0.0, 9.5, 3.1, 0.4, 56.0, 1.8, 12.0, 138.0, 0.0, 0.9, 2.0], ""),
    ("Rye bread", "sandwich", "slice", 48.0, [221.0, 6.8, 40.9, 3.1, 7.6, 1.1, 0.2, 1.3, 32.0, 2.5, 48.0, 249.0, 0.0, 0.0, 0.0], "Harbor Bakery"),
    ("Butter", "cooking-pot", "tsp", 5.0, [741.0, 0.7, 0.6, 0.6, 0.0, 83.0, 52.0, 0.0, 15.0, 0.0, 2.0, 24.0, 0.0, 0.2, 1.2], ""),
    ("Gouda", "pizza", "slice", 30.0, [356.0, 24.9, 0.1, 0.1, 0.0, 28.5, 18.0, 1.9, 780.0, 0.3, 29.0, 100.0, 0.0, 1.5, 0.5], ""),
    ("Greek yogurt", "milk", "cup", 170.0, [97.0, 9.0, 3.6, 3.6, 0.0, 5.0, 3.3, 0.1, 100.0, 0.1, 11.0, 141.0, 0.0, 0.8, 0.0], ""),
    ("Blueberries", "cherry", "handful", 60.0, [57.0, 0.7, 12.1, 10.0, 2.4, 0.3, 0.0, 0.0, 6.0, 0.3, 6.0, 77.0, 9.7, 0.0, 0.0], ""),
    ("Basmati rice, cooked", "soup", "cup", 160.0, [130.0, 2.7, 28.2, 0.1, 0.4, 0.3, 0.1, 0.0, 10.0, 0.2, 12.0, 35.0, 0.0, 0.0, 0.0], ""),
    ("Potatoes", "carrot", "piece", 110.0, [77.0, 2.0, 15.4, 0.8, 2.1, 0.1, 0.0, 0.0, 12.0, 0.8, 23.0, 425.0, 19.7, 0.0, 0.0], ""),
    ("Chicken breast", "drumstick", "piece", 160.0, [165.0, 31.0, 0.0, 0.0, 0.0, 3.6, 1.0, 0.2, 15.0, 1.0, 29.0, 256.0, 0.0, 0.3, 0.1], ""),
    ("Salmon", "fish", "piece", 140.0, [208.0, 20.4, 0.0, 0.0, 0.0, 13.4, 3.1, 0.1, 9.0, 0.3, 27.0, 363.0, 3.9, 3.2, 11.0], ""),
    ("Lentils, cooked", "bean", "cup", 200.0, [116.0, 9.0, 12.2, 1.8, 7.9, 0.4, 0.1, 0.0, 19.0, 3.3, 36.0, 369.0, 1.5, 0.0, 0.0], ""),
    ("Tomatoes", "cherry", "piece", 90.0, [18.0, 0.9, 2.7, 2.6, 1.2, 0.2, 0.0, 0.0, 10.0, 0.3, 11.0, 237.0, 13.7, 0.0, 0.0], ""),
    ("Spinach", "leaf", "handful", 30.0, [23.0, 2.9, 1.4, 0.4, 2.2, 0.4, 0.1, 0.2, 99.0, 2.7, 79.0, 558.0, 28.1, 0.0, 0.0], ""),
    ("Olive oil", "droplet", "tbsp", 13.0, [884.0, 0.0, 0.0, 0.0, 0.0, 100.0, 13.8, 0.0, 1.0, 0.6, 0.0, 1.0, 0.0, 0.0, 0.0], ""),
    ("Walnuts", "nut", "handful", 30.0, [654.0, 15.2, 7.0, 2.6, 6.7, 65.2, 6.1, 0.0, 98.0, 2.9, 158.0, 441.0, 1.3, 0.0, 0.0], ""),
    ("Dark chocolate", "candy", "row", 17.0, [598.0, 7.8, 35.0, 24.0, 10.9, 42.6, 24.5, 0.1, 73.0, 11.9, 228.0, 715.0, 0.0, 0.3, 0.0], "Low Tide Cocoa"),
    ("Coffee", "coffee", "cup", 200.0, [1.0, 0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 3.0, 49.0, 0.0, 0.0, 0.0], ""),
    ("Onion", "leaf", "piece", 90.0, [40.0, 1.1, 7.6, 4.2, 1.7, 0.1, 0.0, 0.0, 23.0, 0.2, 10.0, 146.0, 7.4, 0.0, 0.0], ""),
];

/// Title, icon, portions, minutes, tags, its foods in grams, its steps.
type Recipe = (&'static str, &'static str, i64, i64, &'static [&'static str], &'static [(usize, f64)], &'static [&'static str]);

const RECIPES: &[Recipe] = &[
    ("Lentil soup", "soup", 4, 45, &["soup", "vegetarian"], &[(14, 600.0), (21, 180.0), (15, 360.0), (11, 330.0), (17, 26.0)], &["Chop the onion and fry it in the oil for 5 minutes.", "Cut the potatoes into small cubes, add them with the tomatoes and a litre of water.", "Let it simmer for 20 minutes.", "Add the lentils and cook for 10 minutes more. Salt it at the end."]),
    ("Salmon with potatoes", "fish", 2, 35, &["dinner"], &[(13, 280.0), (11, 550.0), (16, 120.0), (6, 20.0)], &["Boil the potatoes for 20 minutes.", "Fry the salmon on its skin for 6 minutes, turn it, 2 minutes more.", "Let the spinach fall together in butter for 2 minutes."]),
    ("Overnight oats", "wheat", 1, 5, &["breakfast"], &[(0, 60.0), (1, 180.0), (9, 60.0), (18, 15.0)], &["Mix everything but the berries and put it into the fridge for the night.", "Berries on top."]),
    ("Chicken rice bowl", "drumstick", 2, 30, &["dinner", "for training days"], &[(12, 320.0), (10, 320.0), (15, 180.0), (16, 60.0), (17, 13.0)], &["Cook the rice for 12 minutes and let it rest for 5 minutes.", "Fry the chicken for 10 minutes until it is golden.", "Slice everything, oil and salt over it."]),
    ("Rye bread with egg", "sandwich", 1, 10, &["breakfast", "quick"], &[(5, 96.0), (4, 116.0), (6, 10.0), (15, 90.0)], &["Boil the eggs for 7 minutes.", "Butter the bread, slices of egg and tomato on it."]),
];

fn exact(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Four digits are enough for what is in a food, however little it is.
fn digits(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { format!("{v:.3e}").parse().unwrap_or(v) }
}

/// What is in so many grams of a food: energy in kcal, everything else in grams. The table above has minerals and
/// vitamin C in milligrams, the last two vitamins in micrograms.
fn inside(f: usize, grams: f64) -> Map<String, Value> {
    IN.iter().zip(FOODS[f].4).enumerate().filter(|x| x.1.1 > 0.0).map(|(n, (k, v))| (k.to_string(), json!(digits(v * grams / 100.0 * if n < 8 { 1.0 } else if n < 13 { 1e-3 } else { 1e-6 })))).collect()
}

/// The things, and with them what was done and eaten: sets, batteries and meals.
pub fn things(l: &mut Log, now: i64) -> [Vec<Rec>; 3] {
    let foods: Vec<String> = FOODS.iter().enumerate().map(|(n, f)| {
        let mut m = json!({"title": f.0, "icon": f.1, "units": {f.2: f.3}, "per-100": inside(n, 100.0), "source": if f.5.is_empty() { "Umodo's foods" } else { "Label" }});
        if !f.5.is_empty() {
            m["brand"] = json!(f.5);
        }
        l.thing("food", m)
    }).collect();
    let row = |f: usize, grams: f64| json!({"food": foods[f], "title": FOODS[f].0, "amount": grams, "unit": "g", "in": inside(f, grams)});
    let recipes: Vec<String> = RECIPES.iter().map(|r| l.thing("recipe", json!({"title": r.0, "icon": r.1, "portions": r.2, "takes": r.3 * 60, "tag": r.4, "foods": {"rows": r.5.iter().map(|x| row(x.0, x.1)).collect::<Vec<_>>()}, "steps": r.6.join("\n")}))).collect();
    let exercises: Vec<String> = EXERCISES.iter().map(|e| {
        let sets = vec![json!({"reps": e.6, "weight": e.7, "pause": e.9}); 3];
        let mut m = json!({"title": e.0, "icon": e.1, "muscles": e.2, "load": e.3, "needs": e.5, "targets": {"sets": sets}});
        if e.4 {
            m["sides"] = json!("turns");
        }
        if e.0 == "Bench press" {
            m["notes"] = json!("Shoulder blades together, feet on the floor. The bar rests on hook 6.");
        }
        l.thing("exercise", m)
    }).collect();
    let routines: Vec<String> = ROUTINES.iter().map(|r| {
        let plan: Vec<Value> = r.1.iter().map(|(e, n)| {
            let x = &EXERCISES[*e];
            json!({"exercise": exercises[*e], "sets": vec![json!({"reps": x.6, "weight": x.7, "pause": x.9}); *n]})
        }).collect();
        l.thing("routine", json!({"title": r.0, "plan": {"exercises": plan}}))
    }).collect();
    let r = |n: usize| routines[n].as_str();
    l.thing("regime", json!({"title": "Autumn: three days", "active": true, "plan": {"by": "weekday", "days": [r(0), "", r(1), "", r(2), "", ""]}}));
    l.thing("regime", json!({"title": "While travelling", "plan": {"by": "turns", "days": [r(1), r(0), ""]}}));

    let mut c = Chance::new(4242);
    let midnight = now - now.rem_euclid(DAY);
    let (mut sets, mut batteries, mut meals) = (vec![], vec![], vec![]);
    for ago in (0..=280i64).rev() {
        let start = midnight - ago * DAY;
        let week = (2 - ago).rem_euclid(7);
        let k = match week { 0 => 0, 2 => 1, 4 => 2, _ => 9 };
        // Every now and then a day is left out, and so was the summer holiday.
        if k < 3 && ago > 0 && !(200..215).contains(&ago) && (c.next() < 0.88 || ago < 9) {
            let mut at = start + 17 * HOUR + c.whole(28, 50) * MINUTE + c.whole(0, 59_999) * 1000;
            let from = at;
            // From two thirds up to what is lifted now, with weeks where nothing moves.
            let part = 0.68 + 0.32 * (1.0 - ago as f64 / 280.0).powf(0.8);
            for (e, n) in ROUTINES[k].1 {
                let x = &EXERCISES[*e];
                let step = if x.7 >= 40.0 { 2.5 } else { 1.0 };
                let weight = (x.7 * part / step).round() * step;
                let sides: &[&str] = if x.4 { &["left", "right"] } else { &[""] };
                let mut no = 0;
                for s in 0..*n {
                    for side in sides {
                        no += 1;
                        let tired = s as f64 * c.between(0.0, 0.09);
                        let reps = ((x.6 as f64 * (1.06 - tired)).round() as i64).max(1);
                        let long = ((reps as f64 * x.8 * c.between(0.92, 1.1)) * SECOND as f64) as i64;
                        let mut v = json!({"exercise": x.0, "n": no, "reps": reps, "target": {"reps": x.6, "weight": weight, "pause": x.9}});
                        if weight > 0.0 {
                            v["weight"] = json!(weight);
                        }
                        if !side.is_empty() {
                            v["side"] = json!(side);
                        }
                        if c.next() < 0.03 {
                            v["guess"] = json!(["d"]);
                        }
                        sets.push(Rec::new(at, long, v).by("user"));
                        at += long + (x.9 as f64 * c.between(0.85, 1.35) * SECOND as f64) as i64;
                    }
                }
                at += c.whole(60, 200) * SECOND;
            }
            let last = sets.last().unwrap();
            let mut v = json!({"routine": ROUTINES[k].0, "regime": "Autumn: three days", "day": week, "body": exact(78.0 + 4.4 * (ago as f64 / 150.0).min(1.3) + c.between(-0.3, 0.3))});
            if ago == 5 {
                v["notes"] = json!("The deadlift felt light. More next week.");
            } else if ago == 2 {
                v["notes"] = json!("Slept badly, so no heavier squats.");
            }
            batteries.push(Rec::new(from, last.t + last.d - from, v).by("user"));
        }
        // What was eaten since the middle of September.
        if ago < 64 {
            let mut eat = |h: f64, name: &str, rows: Vec<(usize, f64)>, recipe: Option<usize>, c: &mut Chance| {
                let at = start + (h * 60.0) as i64 * MINUTE + c.whole(0, 24) * MINUTE;
                // Dinner of today is planned already.
                let ahead = at > now;
                if ahead && name != "Dinner" {
                    return;
                }
                let mut rows: Vec<Value> = rows.into_iter().map(|(f, g)| row(f, (g * c.between(0.85, 1.15) / 5.0).round() * 5.0)).collect();
                if let Some(r) = recipe {
                    let x = &RECIPES[r];
                    let mut all: Map<String, Value> = Map::new();
                    for (f, g) in x.5 {
                        for (k, v) in inside(*f, *g / x.2 as f64) {
                            let was = all.get(&k).and_then(Value::as_f64).unwrap_or(0.0);
                            all.insert(k, json!(digits(was + v.as_f64().unwrap_or(0.0))));
                        }
                    }
                    rows.insert(0, json!({"recipe": recipes[r], "title": x.0, "amount": 1, "unit": "portion", "in": all}));
                }
                meals.push(Rec::new(at, 0, json!({"name": name, "rows": rows})).by("user"));
            };
            match c.whole(0, 3) {
                0 | 1 => eat(7.5, "Breakfast", vec![(0, 60.0), (1, 200.0), (2, 120.0), (20, 200.0)], None, &mut c),
                2 => eat(7.6, "Breakfast", vec![(5, 96.0), (7, 45.0), (6, 10.0), (20, 200.0)], None, &mut c),
                _ => eat(7.4, "Breakfast", vec![(20, 200.0)], Some(2), &mut c),
            }
            match c.whole(0, 4) {
                0 => eat(12.7, "Lunch", vec![(3, 180.0)], Some(0), &mut c),
                1 => eat(12.8, "Lunch", vec![(5, 144.0), (7, 60.0), (15, 90.0)], None, &mut c),
                2 => eat(12.6, "Lunch", vec![(10, 240.0), (14, 200.0), (17, 13.0), (16, 40.0)], None, &mut c),
                _ => eat(12.9, "Lunch", vec![(8, 170.0), (9, 60.0)], Some(4), &mut c),
            }
            if c.next() < 0.7 {
                eat(16.0, "Snack", vec![if c.next() < 0.5 { (18, 30.0) } else { (19, 34.0) }, (3, 180.0)], None, &mut c);
            }
            match if ago == 0 { 1 } else { c.whole(0, 3) } {
                0 => eat(19.2, "Dinner", vec![(5, 48.0)], Some(0), &mut c),
                1 => eat(19.4, "Dinner", vec![], Some(1), &mut c),
                2 => eat(19.3, "Dinner", vec![(8, 100.0)], Some(3), &mut c),
                _ => eat(19.1, "Dinner", vec![(12, 160.0), (11, 330.0), (17, 13.0), (15, 180.0)], None, &mut c),
            }
        }
    }
    meals.sort_by_key(|r| r.t);
    [sets, batteries, meals]
}
