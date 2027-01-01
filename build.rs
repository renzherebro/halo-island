//! Puts the app icon into the .exe (MSVC builds, which is what GitHub uses).
//! assets/app.res holds the icon; link.exe takes it directly, so no extra crates are needed.
fn main() {
    println!("cargo:rerun-if-changed=assets/app.res");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={dir}/assets/app.res");
    }
}
