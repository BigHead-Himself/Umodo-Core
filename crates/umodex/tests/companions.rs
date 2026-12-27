//! Infos that stand in files: in jinfos and in Umodo's own files.

mod common;
use common::{Dir, found, rename, rows, say, until};
use serde_json::json;
use std::fs;

#[test]
fn beside_a_file() {
    let d = Dir::new("jinfo");
    d.write("a.flac", "a");
    let j = d.write("a.flac.jinfo", r#"{"umodo":"jinfo/1","item":"song","title":"Sinnerman","tags":["live"],"infos":{"rating":4,"city":["Rome","Florence"]}}"#);
    d.write("trip/_.jinfo", r#"{"umodo":"jinfo/1","item":"trip","infos":{"country":"Italy"},"items":[{"item":"day","title":"First day","infos":{"date":"2026-07-15"},"items":[{"item":"meal","title":"Pizza"}]}]}"#);
    d.write("plan.umenu", r#"{"umodo":"menu/1","title":"Work","tags":["office"],"items":[]}"#);
    // What it was before says nothing any more.
    d.write("_saves/plan (as it was).umenu", r#"{"umodo":"menu/1","title":"Work","tags":["office"],"items":[]}"#);
    d.write("broken.txt.jinfo", "{\"umodo\":\"jinfo/1\",");
    let u = d.open("pc");
    until("read", || found(&u, "@song") == ["a.flac"]);
    for (text, want) in [
        ("rating:>3", vec!["a.flac"]),
        ("#live city:florence", vec!["a.flac"]),
        ("@trip", vec!["trip"]),
        ("country:italy", vec!["trip"]),
        ("#office", vec!["plan.umenu"]),
        ("@day", vec!["First day"]),
        ("parent(@day)", vec!["Pizza"]),
        ("child(@day) country:*", vec!["trip"]),
        ("date:2026-07", vec!["First day"]),
    ] {
        assert_eq!(found(&u, text), want, "{text}");
    }
    assert_eq!(rows(&u, "@song", "name")[0].title, "Sinnerman");
    // Changed by hand.
    fs::write(&j, r#"{"umodo":"jinfo/1","item":"song","infos":{"rating":2}}"#).unwrap();
    until("another rating", || found(&u, "rating:2") == ["a.flac"]);
    assert_eq!((found(&u, "#live").len(), rows(&u, "@song", "name")[0].title.as_str()), (0, "a.flac"));
    // Said in Umodo later than it was written; the kind still comes from the file.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    say(&u, &d.path("a.flac"), json!({"set": {"rating": 5}, "add": {"tag": "mine"}}));
    until("the later one counts", || found(&u, "rating:5 #mine @song") == ["a.flac"]);
    assert_eq!(rows(&u, "a.flac", "name").len(), 2, "the file and its jinfo, each once");
    assert!(found(&u, "rating:2").is_empty());
    // The file goes elsewhere without its jinfo, and what was said goes with it.
    rename(d.path("a.flac"), d.path("trip/b.flac")).unwrap();
    until("moved", || found(&u, "rating:5") == ["b.flac"] && found(&u, "@song").is_empty());
    rename(d.path("trip/b.flac"), d.path("a.flac")).unwrap();
    until("and back", || found(&u, "rating:5 @song") == ["a.flac"]);
    fs::remove_file(&j).unwrap();
    until("only what was said", || found(&u, "@song").is_empty() && found(&u, "rating:5") == ["a.flac"]);
}

#[test]
fn many_at_once() {
    let d = Dir::new("each");
    d.write("Music/Nina Simone/Pastel Blues (1965)/10 - Sinnerman.flac", "a");
    d.write("Music/Nina Simone/Pastel Blues (1965)/1 - Be My Husband.flac", "a");
    d.write("Music/Nina Simone/Pastel Blues (1965)/bonus/2 - Left Out.flac", "a");
    d.write("Music/Nina Simone/Little Girl Blue (1959)/3 - Mood Indigo.flac", "a");
    let j = d.write(
        "Music/_.jinfo",
        r#"{"umodo":"jinfo/1","each":[
            {"files":"{artist}/{album} ({year})/{track} - {title}.flac","item":"song","title":"{title}","infos":{"track":"{track}"},"parent":{"album":"{album}"}},
            {"files":"{artist}/{album} ({year})/","item":"album","title":"{album}","infos":{"year":"{year}"},"tags":["y{year}"],"parent":{"artist":"{artist}"}}
        ]}"#,
    );
    let u = d.open("pc");
    until("read", || found(&u, "@song").len() == 3);
    for (text, want) in [
        ("@song track:>5", vec!["10 - Sinnerman.flac"]),
        ("@album year:<1960", vec!["Little Girl Blue (1959)"]),
        ("parent(@album year:1965)", vec!["1 - Be My Husband.flac", "10 - Sinnerman.flac", "bonus"]),
        ("@song ancestor(@artist nina)", vec!["1 - Be My Husband.flac", "3 - Mood Indigo.flac", "10 - Sinnerman.flac"]),
        ("@artist", vec!["Nina Simone"]),
        ("@song =(p.album.year < 1960)", vec!["3 - Mood Indigo.flac"]),
        ("#y1965", vec!["Pastel Blues (1965)"]),
    ] {
        assert_eq!(found(&u, text), want, "{text}");
    }
    assert_eq!(rows(&u, "@song", "track desc").into_iter().map(|r| r.title).collect::<Vec<_>>(), ["Sinnerman", "Mood Indigo", "Be My Husband"]);
    // One more comes, and one goes.
    d.write("Music/Nina Simone/Pastel Blues (1965)/9 - Strange Fruit.flac", "a");
    fs::remove_file(d.path("Music/Nina Simone/Pastel Blues (1965)/10 - Sinnerman.flac")).unwrap();
    until("the new one", || found(&u, "parent(@album year:1965) @song") == ["1 - Be My Husband.flac", "9 - Strange Fruit.flac"]);
    rename(d.path("Music/Nina Simone/Pastel Blues (1965)"), d.path("Music/Nina Simone/Pastel Blues (1966)")).unwrap();
    until("another year", || found(&u, "@album year:1966") == ["Pastel Blues (1966)"] && found(&u, "@album year:1965").is_empty());
    fs::remove_file(j).unwrap();
    until("nothing", || found(&u, "@song | @album | @artist").is_empty());
}
