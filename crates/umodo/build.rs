//! The icon and the version of the program for Windows.

fn main() {
    println!("cargo:rerun-if-changed=umodo.rc");
    println!("cargo:rerun-if-changed=umodo.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("umodo.rc", embed_resource::NONE);
    }
}
