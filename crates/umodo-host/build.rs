//! Gives what goes between Umodo and its apps a number: an app that was made with other messages can't be understood.

fn main() {
    let mut n: u64 = 0xcbf2_9ce4_8422_2325;
    for f in ["src/say.rs", "../umodo-sdk/src/say.rs", "../umodo-sdk/src/cx.rs", "../umodo-sdk/src/manifest.rs", "Cargo.toml"] {
        println!("cargo:rerun-if-changed={f}");
        for b in std::fs::read(f).unwrap_or_default().into_iter().filter(|b| *b != b'\r') {
            n = (n ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    println!("cargo:rustc-env=UMODO_LINK={}", n as u32);
}
