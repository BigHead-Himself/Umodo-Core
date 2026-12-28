//! The mock apps as a separate program: `umodo-mock-app --app tracker`.
//! The shell starts it and talks to it through its standard input and output.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let app = args.iter().position(|a| a == "--app").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "tracker".to_string());
    umodo_mock_app::run(&app, umodo_sdk::link::stdio());
}
