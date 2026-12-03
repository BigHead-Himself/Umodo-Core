//! An app as a separate program: `ab-app --app <name>`, talking to the shell
//! over its standard input and output.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = args.iter().position(|a| a == "--app").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
    app_borrowing::apps::run_named(&name, app_borrowing::link::stdio());
}
