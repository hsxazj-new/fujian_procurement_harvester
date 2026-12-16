fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // gpui-pre's debug frames exceed the Windows linker's default 1 MiB main stack.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:16777216");
    }
}
