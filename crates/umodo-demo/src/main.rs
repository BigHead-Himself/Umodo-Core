//! `umodo-demo <folder>`: makes a main folder with made-up things in it. Then: `umodo --home <folder>`.

fn main() {
    let Some(to) = std::env::args_os().nth(1).map(std::path::PathBuf::from) else {
        eprintln!("umodo-demo <folder>");
        std::process::exit(2);
    };
    if to.join("your-stuff").exists() && !to.join("local/demo.txt").exists() {
        eprintln!("There is a main folder already at {}, and it isn't a demo.", to.display());
        std::process::exit(1);
    }
    let r = umodo_demo::make(&to).and_then(|_| std::fs::write(to.join("local/demo.txt"), "Everything here is made up.").map_err(|e| e.to_string()));
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
    println!("{}", to.display());
}
