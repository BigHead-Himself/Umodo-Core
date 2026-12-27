use super::*;
use crate::time::Now;
use crate::value::{Kind, Value};
use serde_json::json;

/// The tidy form.
fn t(s: &str) -> String {
    parse(s).to_string()
}

/// Tries `one` with many random cases, on eight threads. MORE=20 cargo test: twenty times as many.
fn many(n: usize, one: impl Fn(&mut fastrand::Rng) + Sync) {
    let n = n * std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    std::thread::scope(|s| {
        for seed in 0..8 {
            let one = &one;
            s.spawn(move || {
                let mut rng = fastrand::Rng::with_seed(seed);
                (0..n / 8).for_each(|_| one(&mut rng));
            });
        }
    });
}

fn now() -> Now {
    Now::fixed("2026-12-26T13:45:10Z")
}

#[test]
fn the_examples_of_the_plan() {
    for (typed, tidy) in [
        ("@kiips parent(@website youtube)", "@kiips parent(@website youtube)"),
        ("@rating parent(progress:*)", "@rating parent(progress:*)"),
        ("creative @comment rating:>4 parent(url:* bookmark:true)", "creative @comment rating:>4 parent(url:* bookmark:true)"),
        ("@song r(@album whatever rating:>=4 #noai)", "@song relative(@album whatever rating:>=4 #noai)"),
        (r#"@note heading:"Umodo Apps; Core Apps" path:C:\WORKSPACE\N-ALL"#, r#"@note heading:"Umodo Apps; Core Apps" path:"C:\WORKSPACE\N-ALL""#),
        ("@disk size:>100mb depth:3 ext:blend;aep", "@disk size:>100mb depth:3 ext:blend;aep"),
        ("@hotkey application:obsidian use-count:>99 start-key:capslock", "@hotkey application:obsidian use-count:>99 start-key:capslock"),
        ("@app-span app:blender.exe dc:last7days", "@app-span app:blender.exe created:last7days"),
        ("@progress aggregate(0.1) range(>0.5) website:netflix", "@progress website:netflix aggregate(0.1) range(>0.5)"),
        ("@date aggregate(quarter)", "@date aggregate(3 months)"),
        ("@price aggregate(off)", "@price aggregate(each)"),
        (r#"<@file !"!" | @folder size:>50mb> path:WORKSPACE count:200"#, r#"<@file !"!" | @folder size:>50mb> path:WORKSPACE count:200"#),
        (r#"@"big events""#, r#"@"big events""#),
    ] {
        let s = parse(typed);
        assert_eq!(s.to_string(), tidy);
        assert!(s.hints.is_empty(), "{typed}: {:?}", s.hints);
    }
}

#[test]
fn or_with_spaces_is_the_loosest_and_without_the_tightest() {
    assert_eq!(parse("a b | c d").query, Query::One(vec![parse("a b").query, parse("c d").query]));
    assert_eq!(parse("a|b c").query, Query::All(vec![parse("a|b").query, parse("c").query]));
    assert_eq!(t("jpg|png foo"), "<jpg | png> foo");
    assert_eq!(t("a OR b AND NOT c"), "a | b !c");
    assert_eq!(t("<a|b> <c d>"), "<a | b> c d");
    assert_eq!(t("a | | b |"), "a | b");
    assert_eq!(t("!<a b>"), "!<a b>");
    assert_eq!(t("!!a"), "a");
}

#[test]
fn formulas_with_spaces() {
    let f = |s: &str| Query::Formula(s.into());
    let text = |s: &str| Query::Text(Pattern::text(s));
    for (s, query) in [
        ("=size / length > 5000", f("size / length > 5000")),
        ("=size/length>5000 blue", Query::All(vec![f("size/length>5000"), text("blue")])),
        ("=size / length > 5000 blue", Query::All(vec![f("size / length > 5000"), text("blue")])),
        ("=rating >= 4 and not live blue", Query::All(vec![f("rating >= 4 and not live"), text("blue")])),
        ("=(size / length) * 2 > 5kb | blue", Query::One(vec![f("(size / length) * 2 > 5kb"), text("blue")])),
        ("=rating > 4 OR blue", Query::One(vec![f("rating > 4"), text("blue")])),
        ("<=rating > 4 | blue> sky", Query::All(vec![Query::One(vec![f("rating > 4"), text("blue")]), text("sky")])),
        ("<blue | =rating > 4> sky", Query::All(vec![Query::One(vec![text("blue"), f("rating > 4")]), text("sky")])),
        ("<blue | =rating> 4", Query::All(vec![Query::One(vec![text("blue"), f("rating")]), text("4")])),
        ("=size> 5mb", f("size> 5mb")),
        ("!=live = 1", Query::Not(Box::new(f("live = 1")))),
        // What can't be worked out is a text.
        ("=> x", Query::All(vec![text("=>"), text("x")])),
        ("=4zz", text("=4zz")),
        ("=", Query::Any),
        ("<=rating> - x", Query::All(vec![f("rating"), text("-"), text("x")])),
        (r#"=[birth year] < 1980 & "a b" x"#, Query::All(vec![f(r#"[birth year] < 1980 & "a b""#), text("x")])),
        // A sign that nothing follows is still being typed.
        ("=size /", f("size")),
        ("blue =rating > ", Query::All(vec![text("blue"), f("rating")])),
        ("parent(=rating > 4)", Query::Near { relation: Relation::Parent, of: Box::new(f("rating > 4")) }),
    ] {
        let q = parse(s);
        assert_eq!(q.query, query, "{s}");
        assert_eq!(parse(&q.to_string()).query, query, "{s} -> {q}");
    }
}

#[test]
fn what_is_in_quotes_is_only_text() {
    let q = |s: &str| parse(s).query;
    assert_eq!(q(r#""a b""#), Query::Text(Pattern::text("a b")));
    assert_eq!(q(r#""*""#), Query::Text(Pattern::text("*")));
    assert_eq!(q(r#""say ""hi""""#), Query::Text(Pattern::text("say \"hi\"")));
    assert_eq!(q(r#""rating:>4""#), Query::Text(Pattern::text("rating:>4")));
    assert_eq!(q(r#"photo" (1).jpg""#), Query::Text(Pattern::text("photo (1).jpg")));
    assert_eq!(q(r#""birth year":>1980"#), Query::Key { key: "birth-year".into(), tests: vec![Test::Compare(Op::More, "1980".into())] });
    assert_eq!(q("Birth_Year:>1980"), q("birth-year:>1980"));
}

#[test]
fn names_that_look_like_syntax() {
    let text = |s: &str| assert_eq!(parse(s).query, Query::Text(Pattern::text(s)), "{s}");
    for s in ["photo(1).jpg", "c(1).txt", "C:/Users/me", r"C:\Users\me", "https://example.org/a", "12:30", "a=b", "-foo", "C++", "a..b", "100%", "it's"] {
        text(s);
    }
    assert!(parse("*.jpg").query == Query::Text(Pattern { pieces: vec![Piece::Some, Piece::Text(".jpg".into())], ..Default::default() }));
    assert!(matches!(parse("s(1)").query, Query::Near { relation: Relation::Sibling, .. }));
}

#[test]
fn values() {
    let tests = |s: &str| match parse(s).query {
        Query::Key { tests, .. } => tests,
        q => panic!("{s}: {q:?}"),
    };
    assert_eq!(tests("rating:*"), [Test::Has]);
    assert_eq!(tests(r#"rating:"""#), [Test::Empty]);
    assert_eq!(tests("rating:3..5"), [Test::Between("3".into(), "5".into())]);
    assert_eq!(tests("rating:3.."), [Test::Compare(Op::MoreOrSame, "3".into())]);
    assert_eq!(tests("size>5mb"), [Test::Compare(Op::More, "5mb".into())]);
    assert_eq!(tests("dm:2026-01..2026-03;today").len(), 2);
    assert_eq!(tests(r"path:..\x"), [Test::Like(Pattern::text(r"..\x"))]);
    assert_eq!(tests("name:case:Foo"), tests("case:name:Foo"));
    assert_eq!(tests("artist:=dylan"), [Test::Compare(Op::Same, "dylan".into())]);
    // The > closes the group unless something to compare with follows it.
    assert_eq!(t("<ext:jpg size:>50mb>|x"), "<ext:jpg size:>50mb | x>".trim_matches(['<', '>']));
    assert_eq!(t("<a size:>> b"), "a b");
}

#[test]
fn everything_habits() {
    assert_eq!(t("file: ext:jpg"), "@file ext:jpg");
    assert_eq!(t("folder:work"), "@folder work");
    assert_eq!(t("case:Foo"), "case:Foo");
    assert_eq!(t("regex:^a(b|c)$ d"), r#"regex:"^a(b|c)$" d"#);
    assert_eq!(t("path:regex:foo\\d+"), "regex:path:foo\\d+");
    assert_eq!(t("wfn:foo.txt"), "whole:foo.txt");
    assert_eq!(t("attrib:rh"), "is:read-only is:hidden");
    assert_eq!(t("is:hidden;system"), "is:hidden;system");
    assert_eq!(t("empty:"), "is:empty");
    assert_eq!(t("dupe:size;name ext:jpg"), "ext:jpg dupe:size;name");
    assert_eq!(t("datemodified:today"), "modified:today");
    assert_eq!(t("*.jpg|*.png"), "*.jpg | *.png");
}

#[test]
fn still_being_typed() {
    for s in [
        "",
        " ",
        "!",
        "@",
        "#",
        "size:",
        "size:>",
        "<",
        "< ",
        "a |",
        "parent(",
        "parent(@web",
        "\"abc",
        "a b (",
        "=",
        "=(",
        "@song rating:",
        "|",
        "regex:",
        "path:regex:",
        "a:b:c:",
        ">",
        ")",
        "r(p(",
        "\"\"",
        "@\"",
        "!<",
        "count:",
        "aggregate(",
        "range(>",
        "..",
        "x:..",
        "\"a\":",
        "file:folder:",
    ] {
        let q = parse(s);
        let _ = explain(&q, &now());
        assert_eq!(parse(&q.to_string()).query, q.query, "{s} -> {q}");
    }
    assert_eq!(t("@song size:"), "@song");
    assert_eq!(t("parent(@web"), "parent(@web)");
    assert_eq!(parse("parent(@web").hints.len(), 1);
}

#[test]
fn hints() {
    let h = |s: &str| parse(s).hints.iter().map(|h| h.say.clone()).collect::<Vec<_>>().join("; ");
    assert!(h("sort:size x").contains("belongs to the view"));
    assert!(h("size:big").contains("isn't a size"));
    assert!(h("modifed:today").contains("did you mean modified"));
    assert!(h("dm:7/15/2026").contains("isn't a time"));
    assert!(h("regex:a(").contains("not a regular expression"));
    assert!(h("is:hiden").contains("did you mean hidden"));
    assert!(h("a >").contains("nothing was opened"));
    assert!(h("parent(count:3)").contains("whole search"));
    assert_eq!(h("size:huge dm:last7days dc:<2h"), "");
    assert_eq!(h("=size / length > 5000 p.album.year:1965 https://a.example.com:80/x"), "");
    assert!(h("=size / (length").is_empty() && h("=siz(3) x").contains("there is no function siz"));
    assert!(h("=4zz").contains("isn't a unit"));
    assert!(h("=size /").contains("has to follow"));
    assert!(h("blue album.year:1965").contains("r.album.year:1965"));
    assert!(h("album.year:>1965").contains("r.album.year:>1965"));
}

#[test]
fn the_tidy_form_is_the_same_search() {
    many(60_000, |rng| {
        let q = any(rng, 0);
        let q = super::all(vec![q]);
        let s = Search { query: q.clone(), ..parse("") };
        let text = s.to_string();
        let back = parse(&text);
        assert_eq!(back.query, q, "{text}");
        assert_eq!(back.to_string(), text);
        let _ = explain(&back, &now());
    });
}

fn any(rng: &mut fastrand::Rng, depth: usize) -> Query {
    let words = [
        "a",
        "foo",
        "my file",
        "x|y",
        "a;b",
        "say \"hi\"",
        "*",
        "é",
        "C:/x y",
        "OR",
        "!no",
        "@at",
        "#tag",
        "k:v",
        "<g>",
        "f(1)",
        ")",
        "a..b",
        "=1",
        ">4",
        "\\",
        "\"",
        "size>5",
    ];
    let word = |rng: &mut fastrand::Rng| words[rng.usize(0..words.len())].to_string();
    let pattern = |rng: &mut fastrand::Rng| {
        let mut p = Pattern::text(&word(rng));
        if rng.u8(0..4) == 0 {
            p.pieces.push([Piece::Some, Piece::Any, Piece::One][rng.usize(0..3)].clone());
            p.pieces.push(Piece::Text(word(rng)));
        }
        if rng.u8(0..4) == 0 {
            p.fit = [Fit::Whole, Fit::Word, Fit::Start, Fit::End][rng.usize(0..4)];
            p.exact.case = rng.bool();
        } else if rng.u8(0..8) == 0 {
            p = Pattern {
                pieces: vec![Piece::Text(["^a$", "(x|y) z", "a;b", "\\d+\"", "[a-z]>"][rng.usize(0..5)].into())],
                fit: Fit::Regex,
                exact: Default::default(),
            };
        }
        p
    };
    match rng.u8(0..if depth > 3 { 6 } else { 10 }) {
        0 | 1 => Query::Text(pattern(rng)),
        2 => Query::Kind((0..rng.usize(1..3)).map(|_| word(rng)).collect()),
        3 => Query::Tag(vec![word(rng)]),
        4 => {
            // All values of one key fit in the same way.
            let mut first = pattern(rng);
            // case:name:=Foo is whole:case:name:Foo, so there is no comparing with = then.
            first.exact.case = false;
            let n = if first.fit == Fit::Regex { 1 } else { rng.usize(1..4) };
            let tests = (0..n)
                .map(|_| match rng.u8(0..6) {
                    0 if n > 1 => Test::Has,
                    1 if n > 1 => Test::Empty,
                    2 => Test::Compare([Op::Less, Op::More, Op::LessOrSame, Op::MoreOrSame, Op::Same][rng.usize(0..5)], word(rng)),
                    3 => Test::Between("1".into(), "2026-07".into()),
                    _ => Test::Like(Pattern { pieces: if n == 1 { first.pieces.clone() } else { vec![Piece::Text(word(rng))] }, ..first.clone() }),
                })
                .collect();
            Query::Key { key: ["rating", "birth-year", "size", "x1"][rng.usize(0..4)].into(), tests }
        }
        5 => Query::Formula(["size", "size / 2 > 3", "not a", "a and not b", "(a / 2)", "a>b", "[birth year] = 1980"][rng.usize(0..7)].into()),
        6 => super::all((0..rng.usize(2..4)).map(|_| any(rng, depth + 1)).collect()),
        7 => super::one((0..rng.usize(2..4)).map(|_| any(rng, depth + 1)).collect()),
        8 => super::not(any(rng, depth + 1)),
        _ => Query::Near { relation: Relation::ALL[rng.usize(0..6)], of: Box::new(any(rng, depth + 1)) },
    }
}

#[test]
fn any_text_is_a_search() {
    let bits = [
        "a", " ", " ", " = ", " / ", "not", "mod", "-", "|", "!", "<", ">", "(", ")", "\"", ":", ";", "@", "#", "=", "*", "?", "..", "parent(", "size:", ">4",
        "é", "regex:", "\\", "/", "OR ", "path:", "file:", "case:", "1kb", "count:",
    ];
    many(120_000, |rng| {
        let s: String = (0..rng.usize(0..12)).map(|_| bits[rng.usize(0..bits.len())]).collect();
        let q = parse(&s);
        let tidy = q.to_string();
        let back = parse(&tidy);
        assert_eq!(back.query, q.query, "{s} -> {tidy}");
        for (r, _) in &q.parts {
            assert!(s.get(r.clone()).is_some(), "{s} {r:?}");
        }
    });
}

#[test]
fn comparing_values() {
    let yes = |test: &str, v: serde_json::Value, kind: Option<Kind>| {
        let Query::Key { tests, .. } = parse(&format!("k1:{test}")).query else { panic!("{test}") };
        tests.iter().any(|t| Matcher::new(t, &now()).matches(&Value::read(&v, kind)))
    };
    for (test, v) in [
        (">4", json!(4.5)),
        ("4", json!(4.0)),
        ("4", json!("4 seasons")),
        ("dylan", json!("Bob Dylan")),
        ("=dylan", json!("Dylan")),
        ("cafe", json!("Café")),
        ("bob*", json!("Bob Dylan")),
        ("3..5", json!(5)),
        ("true", json!(true)),
        ("yes", json!(true)),
        ("2026-07", json!("2026-07-15")),
        (">2026-07", json!("2026-08-01")),
        (">=2026-07", json!("2026-07-01")),
        ("today", json!("2026-12-26T10:00Z")),
        ("<7d", json!("2026-12-24")),
        (">7d", json!("2026-12-01")),
        (">7d", json!("9 days")),
        (">1h", json!({"duration":"90m"})),
        ("rome;florence", json!(["Rome", "Pisa"])),
        (">1000", json!({"amount":1250,"unit":"EUR"})),
        ("2026-07-18", json!({"from":"2026-07-15","to":"2026-07-20"})),
        ("*", json!("x")),
        ("\"\"", json!("")),
        (">1980", json!(1998)),
        (">1980", json!("1998")),
        ("word:bob", json!("bob-dylan")),
        ("case:Bob", json!("Bob")),
        (">apple", json!("banana")),
        ("regex:^b.b", json!("Bob Dylan")),
        ("dune", json!({"item":"0193","title":"Dune"})),
        ("pic23", json!({"file":"../Album/pic23.png"})),
        ("<=2026-12", json!("2026-12-31")),
    ] {
        assert!(yes(test, v.clone(), None), "{test} should find {v}");
    }
    for (test, v) in [
        (">4", json!(4)),
        ("4", json!(14)),
        ("=dylan", json!("Bob Dylan")),
        ("bob*", json!("My Bob")),
        ("true", json!(false)),
        ("2026-07", json!("2026-08-01")),
        (">2026-07", json!("2026-07-31")),
        ("<7d", json!("2026-12-01")),
        ("<7d", json!("2027-02-01")),
        ("*", json!(null)),
        ("\"\"", json!("x")),
        ("word:bob", json!("bobby")),
        ("case:bob", json!("Bob")),
        (">7d", json!("3 days")),
        ("<2026-07", json!("2026-07-01")),
    ] {
        assert!(!yes(test, v.clone(), None), "{test} should not find {v}");
    }
    let size = |test: &str, bytes: u64| yes(test, json!(bytes), Some(Kind::Size));
    assert!(size("1kb", 1024) && size("1kb", 2047) && !size("1kb", 2048) && !size("1kb", 1023));
    assert!(size(">1kb", 1025) && !size(">1kb", 1024) && size("=1kb", 1024) && !size("=1kb", 1025) && size("huge", 20 << 20) && size("1.5kb", 1540));
    assert!(size("1kb..2kb", 2048) && !size("1kb..2kb", 2049) && size("100", 100) && !size("100", 101));
}

#[test]
fn in_plain_words() {
    let e = |s: &str| explain(&parse(s), &now());
    for (s, say) in [
        ("@song rating:>4 !artist:dylan", "Songs whose rating is above 4 and without “dylan” in the artist."),
        (
            "creative @comment rating:>4 parent(url:* bookmark:true)",
            "Comments with “creative” in the name, whose rating is above 4 and with a parent among things that have a url and whose bookmark is true.",
        ),
        ("a|b c", "Things with “a” or “b” in the name and with “c” in the name."),
        ("@photo dm:last-week", "Photos changed from Mon 14 Dec 2026 to Sun 20 Dec 2026."),
        ("dm:>1y city:rome;florence", "Things changed more than 1y ago (before Fri 26 Dec 2025, 13:45:10) and with “rome” or “florence” in the city."),
    ] {
        assert_eq!(e(s), say);
    }
    // Printed for reading: cargo test in_plain_words -- --nocapture
    for s in [
        "@song rating:>4 !artist:dylan",
        "creative @comment rating:>4 parent(url:* bookmark:true)",
        "@disk size:>100mb depth:3 ext:blend;aep",
        r#"<@file !"!" | @folder size:>50mb> path:WORKSPACE count:200"#,
        "@app-span app:blender.exe dc:last7days",
        "dm:last-week *.jpg",
        "dm:>1y size:1mb",
        "@folder child(ext:flac) !child(ext:mp3)",
        "@photo #trip|#family dm:2026-07",
        "report !draft|old",
        "ext:jpg dupe:size;name",
        "@movies !rating:*",
        "case:README",
        "dm:<2h",
        "a|b c",
        "in:C:/Music is:hidden",
        "content:invoice dm:2026-01..2026-03",
        "@kiips p(@website youtube)",
    ] {
        println!("{s}\n    {}", e(s));
    }
}

/// The stretches that an index works with say the same as trying every value.
#[test]
fn stretches_of_numbers_and_times() {
    use crate::time::{Now, Time};
    use crate::value::Value;
    let now = Now::fixed("2026-12-26T12:00:00Z");
    let mut n = 0;
    for t in [
        "1kb", "=1kb", ">1kb", "<1.5kb", ">=0", "<=1536", "<=1536.5", "=1536.5", "1kb..2kb", "0", "=0", ">-5", "<-5", "<=-5", "=-5", "*", "\"\"", "empty",
        "tiny", "1536", "1.5kb", ">1.5mb", "5..3",
    ] {
        let s = parse(&format!("size:{t}"));
        let Query::Key { tests, .. } = &s.query else { panic!("{t}: {:?}", s.query) };
        let m = Matcher::new(&tests[0], &now);
        let r = m.whole_numbers().unwrap_or_else(|| panic!("size:{t} isn't about numbers"));
        for x in (0..40).chain(1000..2100).chain([10239, 10240, 1048575, 1048576, 1572863, 1572864, 1572865, 1677721, 1677722, 1 << 40]) {
            assert_eq!(r.contains(&x), m.matches(&Value::Number(x as f64)), "size:{t} with {x}: {r:?}");
            n += 1;
        }
    }
    let day = 86_400_000_000i64;
    for t in [
        "today",
        "yesterday",
        "last-week",
        "last7days",
        "<2h",
        ">2h",
        "2026",
        "2026-12",
        "=2026-12",
        ">2026-12-24",
        "<2026-12-24",
        ">=2026-12-24",
        "<=2026-12-24",
        "2026-12-20..2026-12-24",
        ">1y",
        "<=3d",
        "*",
        "2026-12-26T11:59",
    ] {
        let s = parse(&format!("dm:{t}"));
        let Query::Key { tests, .. } = &s.query else { panic!("{t}") };
        let m = Matcher::new(&tests[0], &now);
        let r = m.moments().unwrap_or_else(|| panic!("dm:{t} isn't about times"));
        let mut rng = fastrand::Rng::with_seed(3);
        for i in 0..600 {
            let x = if i < 60 { now.at - i * day / 2 } else { now.at + day - rng.i64(0..400 * day) };
            let text = crate::time::utc_text(x);
            let v = Value::Time(Time::read(&text).unwrap(), text.clone());
            assert_eq!(r.contains(&x), m.matches(&v), "dm:{t} with {text}: {r:?}");
            n += 1;
        }
    }
    assert!(n > 20_000);
    let s = parse("size:big");
    let Query::Key { tests, .. } = &s.query else { panic!() };
    assert_eq!(Matcher::new(&tests[0], &now).whole_numbers(), None);
}

#[test]
fn stars_across_folders() {
    let fits = |p: &str, t: &str| match parse(p).query {
        Query::Text(p) => TextMatcher::new(&p).matches(t),
        q => panic!("{q:?}"),
    };
    for (p, yes, no) in [
        ("a/**/b", vec!["a/b", "a/x/b", "a/x/y/b"], vec!["a/xb", "ab", "x/a/b"]),
        ("**/b", vec!["b", "a/b", "a/x/b"], vec!["ab", "a/xb"]),
        ("a/**", vec!["a/", "a/b", "a/b/c"], vec!["a", "b/a/c"]),
        ("a**b", vec!["ab", "a/x/b", "axb"], vec!["ba"]),
        ("a/*/b", vec!["a/x/b", "a//b"], vec!["a/b", "a/x/y/b"]),
    ] {
        yes.iter().for_each(|t| assert!(fits(p, t), "{p} and {t}"));
        no.iter().for_each(|t| assert!(!fits(p, t), "{p} and not {t}"));
    }
}

#[test]
fn infos_of_what_is_connected() {
    let now = now();
    for (text, tidy, means) in [
        ("p.album.year:1965", "p.album.year:1965", "Things whose album's year is 1965."),
        ("p.album.p.artist.\"birth year\":>1930", "p.album.p.artist.birth-year:>1930", "Things whose album's artist's birth year is above 1930."),
        ("\"p.artist.Birth Year\":1933", "p.artist.birth-year:1933", "Things whose artist's birth year is 1933."),
        ("@song p.album.year>1960", "@song p.album.year:>1960", "Songs whose album's year is above 1960."),
        ("r.album.genre:jazz;soul", "r.album.genre:jazz;soul", "Things with “jazz” or “soul” in the connected album's genre."),
        ("!p.album.year:*", "!p.album.year:*", "Things without an album's year."),
        ("c.file.size:>1gb", "c.file.size:>1gb", "Things whose child file's size is above 1 GB."),
    ] {
        let s = parse(text);
        assert_eq!((s.query.to_string().as_str(), explain(&s, &now).as_str()), (tidy, means), "{text}");
        assert_eq!(parse(tidy).query, s.query);
    }
    // Names of files and addresses.
    for text in ["site.com:8080", "a.b:c", "v1.p:x", "p.:x"] {
        assert!(matches!(parse(text).query, Query::Text(_)), "{text}");
    }
    let path = crate::infos::InfoPath::read("p.album.p.artist.genre").unwrap();
    let Query::Key { tests, .. } = parse("genre:jazz").query else { panic!() };
    assert_eq!(
        Query::near(&path, &tests).to_string(),
        "parent(@album parent(@artist genre:jazz | relative(@genre jazz)))"
            .replace("parent(@artist genre:jazz | relative(@genre jazz))", "parent(@artist <genre:jazz | relative(@genre jazz)>)")
    );
}
