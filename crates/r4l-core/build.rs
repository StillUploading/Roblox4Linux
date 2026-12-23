use std::process::Command;

fn main() {
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let lib = format!("{out}/libr4lshim.a");
    let mut objs = Vec::new();
    for (src, name) in [
        ("shim/bionic_shim.c", "bionic_shim.o"),
        ("shim/egl_gles_shim.c", "egl_gles_shim.o"),
        ("shim/audio_shim.c", "audio_shim.o"),
    ] {
        println!("cargo:rerun-if-changed={src}");
        let obj = format!("{out}/{name}");
        let ok = Command::new("gcc")
            .args(["-O2", "-fPIC", "-Wall", "-Wextra", "-c", src, "-o", &obj])
            .status()
            .expect("gcc introuvable");
        assert!(ok.success(), "compilation du shim {src} echouee");
        objs.push(obj);
    }
    let ok = Command::new("ar")
        .arg("rcs")
        .arg(&lib)
        .args(&objs)
        .status()
        .expect("ar introuvable");
    assert!(ok.success(), "archive du shim echouee");
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=r4lshim");
}
