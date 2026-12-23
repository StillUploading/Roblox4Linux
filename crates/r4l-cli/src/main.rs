//! r4l : CLI du projet Roblox4Linux (jalon M1).

use r4l_core::apk;
use r4l_core::bionic;
use r4l_core::elf::ElfInfo;
use r4l_core::hash::sha256_hex;
use r4l_core::loader::LoadedLib;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Dossier contenant les APK Roblox officiels fournis par l'utilisateur.
/// Priorite : R4L_APK_DIR, puis ./apk, puis ~/.local/share/roblox4linux/apk.
fn default_apk_dir() -> String {
    if let Ok(v) = std::env::var("R4L_APK_DIR") {
        if !v.is_empty() {
            return v;
        }
    }
    let local = PathBuf::from("apk");
    if local.is_dir() {
        return local.display().to_string();
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    format!("{home}/.local/share/roblox4linux/apk")
}

fn usage() {
    eprintln!(
        "r4l {version}
usage:
  r4l verify <apk>...         hash SHA-256, ABI, bloc de signature, entrees .so
  r4l inspect <fichier.so>    resume ELF (NEEDED, exports, imports, relocations)
  r4l load <fichier.so>       mappe + relogue + resout les symboles (sans executer)
  r4l symbols <fichier.so>    liste 'host|impl|stub <nom>' (pour generer host_table.rs)
  r4l jni <fichier.so>        appelle JNI_OnLoad dans un processus fils (JavaVM minimal)
  r4l run <fichier.so>        essaie l'init native GameActivity (JNI simule, NDK de base)
  r4l report [apk_dir]        verification + analyse d'ecart sur les APK Roblox fournis
  r4l selftest                compile un .so de test, le charge et l'execute
  r4l bench-cmd <out.csv>     affiche la commande r4l instrumentee MangoHud",
        version = env!("CARGO_PKG_VERSION")
    );
}

fn cmd_verify(paths: &[String]) -> i32 {
    let mut rc = 0;
    for p in paths {
        match apk::verify(Path::new(p)) {
            Ok(r) => {
                println!("{}", r.path.display());
                println!("  sha256        : {}", r.sha256);
                println!("  taille        : {:.1} Mo", r.size as f64 / 1048576.0);
                println!("  entrees zip   : {}", r.entries);
                println!("  ABI           : {}", if r.abis.is_empty() { "(aucune)".into() } else { r.abis.join(", ") });
                println!("  .so embarquees: {}", r.so_count);
                println!(
                    "  bloc signature: {}",
                    if r.signing_block { "present (APK Sig Block 42)" } else { "ABSENT" }
                );
            }
            Err(e) => {
                eprintln!("{}: ERREUR {e}", p);
                rc = 1;
            }
        }
    }
    rc
}

fn cmd_inspect(path: &str) -> i32 {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("lecture {path}: {e}");
            return 1;
        }
    };
    let info = match ElfInfo::parse(&bytes) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("parse {path}: {e}");
            return 1;
        }
    };
    println!("{path}");
    println!("  sha256     : {}", sha256_hex(&bytes));
    println!("  NEEDED     : {}", info.needed.join(", "));
    println!("  exports    : {}", info.exports.len());
    println!("  imports    : {}", info.undefined.len());
    println!("  relocations: {}", info.rela.len());
    let mut fam: BTreeMap<&str, usize> = BTreeMap::new();
    for s in &info.undefined {
        *fam.entry(bionic::classify(s)).or_default() += 1;
    }
    println!("  familles d'imports:");
    let mut v: Vec<_> = fam.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, n) in v {
        println!("    {k:<22} {n}");
    }
    0
}

fn print_load_stats(lib: &LoadedLib) {
    let st = &lib.stats;
    println!("  base          : {:p} (bias {:#x}, span {:#x})", lib.base, lib.bias, lib.span);
    println!(
        "  relocations   : {} appliquees, {} ignorees (types non geres)",
        st.relocs_applied, st.relocs_skipped
    );
    println!(
        "  symboles      : {} via shim, {} via hote, {} -> stub, {} uniques en stub",
        st.impl_resolved,
        st.host_resolved,
        st.stub_resolved,
        st.stub_symbols.len()
    );
}

fn cmd_symbols(path: &str) -> i32 {
    let lib = match LoadedLib::load(Path::new(path)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("chargement {path}: {e}");
            return 1;
        }
    };
    let mut lines: Vec<(u8, String)> = Vec::new();
    for n in &lib.stats.impl_symbols {
        lines.push((0, n.clone()));
    }
    for n in &lib.stats.host_symbols {
        lines.push((1, n.clone()));
    }
    for n in &lib.stats.stub_symbols {
        lines.push((2, n.clone()));
    }
    lines.sort_by(|a, b| a.1.cmp(&b.1));
    for (k, n) in lines {
        let tag = ["impl", "host", "stub"][k as usize];
        println!("{tag} {n}");
    }
    0
}

fn cmd_run(path: &str) -> i32 {
    let p = Path::new(path);
    match r4l_core::jni::run_activity_init(p) {
        Ok(out) => {
            println!(
                "initializeNativeCode -> {:#x} (completed={}, signal={})",
                out.ret, out.completed, out.signal
            );
            if out.signal != 0 || !out.completed { 1 } else { 0 }
        }
        Err(e) => {
            eprintln!("run: {e}");
            1
        }
    }
}

fn cmd_jni(path: &str) -> i32 {
    let p = Path::new(path);
    match r4l_core::jni::run_jni_onload(p) {
        Ok(out) => {
            println!(
                "JNI_OnLoad -> {:#010x} (JNI_VERSION_1_6 attendu ; signal={}, ok={})",
                out.ret, out.signal, out.ok
            );
            if out.signal != 0 || !out.ok { 1 } else { 0 }
        }
        Err(e) => {
            eprintln!("jni: {e}");
            1
        }
    }
}

fn cmd_load(path: &str) -> i32 {
    let p = Path::new(path);
    match LoadedLib::load(p) {
        Ok(lib) => {
            println!("charge: {path}");
            print_load_stats(&lib);
            println!("  NEEDED: {}", lib.info.needed.join(", "));
            println!(
                "  init ELF: DT_INIT={:?} INIT_ARRAY={:?} -> {} constructeurs",
                lib.info.init,
                lib.info.init_array,
                lib.init_functions().len()
            );
            let mut fam: BTreeMap<&str, usize> = BTreeMap::new();
            for s in &lib.stats.stub_symbols {
                *fam.entry(bionic::classify(s)).or_default() += 1;
            }
            let mut v: Vec<_> = fam.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            println!("  stubs par famille:");
            for (k, n) in v {
                println!("    {k:<22} {n}");
            }
            0
        }
        Err(e) => {
            eprintln!("echec chargement {path}: {e}");
            1
        }
    }
}

fn tmp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("r4l");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn cmd_report(dir: &str) -> i32 {
    let dir = Path::new(dir);
    println!("== r4l report == dir: {}", dir.display());
    let base = dir.join("base.apk");
    let split = dir.join("split_config.x86_64.apk");
    for f in [&base, &split] {
        if !f.exists() {
            eprintln!("fichier absent: {} (fournir les APK officiels via R4L_APK_DIR ou ./apk)", f.display());
            return 1;
        }
    }
    let mut rc = 0;
    for f in [&base, &split] {
        if cmd_verify(&[f.display().to_string()]) != 0 {
            rc = 1;
        }
    }
    let apk = match apk::Apk::open(&split) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ouverture split: {e}");
            return 1;
        }
    };
    let so_name = "lib/x86_64/libroblox.so";
    let so = match apk.read(so_name) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("extraction {so_name}: {e}");
            return 1;
        }
    };
    println!("\n== {so_name} ==\n  taille : {:.1} Mo\n  sha256 : {}", so.len() as f64 / 1048576.0, sha256_hex(&so));
    let info = match ElfInfo::parse(&so) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("parse ELF: {e}");
            return 1;
        }
    };
    println!("  NEEDED : {}", info.needed.join(", "));
    println!("  exports: {} | imports: {} | relocations: {}", info.exports.len(), info.undefined.len(), info.rela.len());
    println!("  JNI_OnLoad exporte: {}", info.export_value("JNI_OnLoad").is_some());
    let missing_needed: Vec<&str> = info
        .needed
        .iter()
        .map(|s| s.as_str())
        .filter(|n| !bionic::BIONIC_LIBS.contains(n))
        .collect();
    println!("  NEEDED hors shim bionic connu: {:?}", missing_needed);

    // Ecriture temporaire pour le chargeur
    let path = tmp_dir().join("report-libroblox.so");
    if let Err(e) = std::fs::write(&path, &so) {
        eprintln!("ecriture temporaire: {e}");
        return 1;
    }
    match LoadedLib::load(&path) {
        Ok(lib) => {
            println!("\n== chargement + relocations ==");
            print_load_stats(&lib);
            let stubs = &lib.stats.stub_symbols;
            let mut fam: BTreeMap<&str, usize> = BTreeMap::new();
            for s in stubs {
                *fam.entry(bionic::classify(s)).or_default() += 1;
            }
            let mut v: Vec<_> = fam.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            println!("  famille                    stubs   (symboles a implementer dans le shim)");
            let mut acc = 0;
            for (k, n) in &v {
                acc += n;
                println!("  {k:<26} {n:>5}");
            }
            println!("  TOTAL                      {acc:>5}");
            let ndk: Vec<&String> = stubs.iter().filter(|s| bionic::classify(s).starts_with("NDK")).collect();
            let gl: Vec<&String> = stubs.iter().filter(|s| matches!(bionic::classify(s), "GLES" | "EGL")).collect();
            println!("\n  NDK ({}): {}", ndk.len(), ndk.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            let gl_only: Vec<&String> = gl.iter().filter(|s| bionic::classify(s) == "GLES").copied().collect();
            println!("\n  GLES ({}): {}", gl_only.len(), gl_only.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            let egl_only: Vec<&String> = gl.iter().filter(|s| bionic::classify(s) == "EGL").copied().collect();
            println!("\n  EGL ({}): {}", egl_only.len(), egl_only.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            println!("\n  host-resolus (extrait): {}", lib.stats.host_symbols.iter().take(30).cloned().collect::<Vec<_>>().join(", "));
            let other: Vec<&String> = stubs.iter().filter(|s| bionic::classify(s) == "autre").collect();
            println!("\n  autre ({}): {}", other.len(), other.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            let _ = std::fs::remove_file(&path);
        }
        Err(e) => {
            println!("\n== chargement ==\n  ECHEC: {e}");
            let _ = std::fs::remove_file(&path);
            rc = 1;
        }
    }
    rc
}

const TESTLIB_C: &str = r#"
#include <stdio.h>
static const char *msg = "hello from r4l selftest .so";
int r4l_hello(void) { puts(msg); return 0; }
int r4l_add(int a, int b) { return a + b; }
"#;

fn cmd_selftest() -> i32 {
    let d = tmp_dir();
    let src = d.join("selftest.c");
    let so = d.join("selftest.so");
    if let Err(e) = std::fs::write(&src, TESTLIB_C) {
        eprintln!("ecriture source: {e}");
        return 1;
    }
    let cc = Command::new("gcc")
        .args(["-shared", "-fPIC", "-O2", "-o"])
        .arg(&so)
        .arg(&src)
        .status();
    match cc {
        Ok(s) if s.success() => {}
        _ => {
            eprintln!("gcc a echoue");
            return 1;
        }
    }
    let lib = match LoadedLib::load(&so) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("chargement selftest.so: {e}");
            return 1;
        }
    };
    println!("[selftest] chargement + relocations OK");
    print_load_stats(&lib);
    let has_add = lib.export_addr("r4l_add").is_some();
    let has_hello = lib.export_addr("r4l_hello").is_some();
    println!("[selftest] exports r4l_add={has_add} r4l_hello={has_hello}");
    if !(has_add && has_hello) {
        return 1;
    }
    let r = unsafe { lib.call_i32("r4l_hello") };
    match r {
        Some(0) => {
            println!("[selftest] appel r4l_hello() -> 0 : OK");
            0
        }
        other => {
            eprintln!("[selftest] appel r4l_hello() -> {other:?} : ECHEC");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rc = match args.first().map(|s| s.as_str()) {
        Some("verify") if args.len() > 1 => cmd_verify(&args[1..]),
        Some("inspect") if args.len() > 1 => cmd_inspect(&args[1]),
        Some("load") if args.len() > 1 => cmd_load(&args[1]),
        Some("symbols") if args.len() > 1 => cmd_symbols(&args[1]),
        Some("jni") if args.len() > 1 => cmd_jni(&args[1]),
        Some("run") if args.len() > 1 => cmd_run(&args[1]),
        Some("report") => {
            let d = args.get(1).cloned().unwrap_or_else(default_apk_dir);
            cmd_report(&d)
        }
        Some("selftest") => cmd_selftest(),
        _ => {
            usage();
            2
        }
    };
    std::process::exit(rc);
}
