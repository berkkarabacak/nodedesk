fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Parts of Windows come from the folder of Windows only. Next to this program somebody could put others.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
