fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-search=native=.tools");
        println!("cargo:rustc-link-lib=static=raylib");
        for lib in ["winmm", "gdi32", "opengl32", "shell32"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    } else {
        println!("cargo:rustc-link-lib=raylib");
    }
}
