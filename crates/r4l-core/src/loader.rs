//! Chargeur ELF64 x86_64 minimal : mappe les PT_LOAD, applique les RELA
//! (RELATIVE, 64, GLOB_DAT, JUMP_SLOT) et resout les symboles importes via
//! dlsym(RTLD_DEFAULT) puis via un stub unique.

use crate::elf::ElfInfo;
use std::collections::BTreeSet;
use std::ffi::{c_void, CString};
use std::fs::File;
use std::os::unix::io::AsRawFd;
use std::path::Path;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn dlsym(handle: *mut c_void, sym: *const i8) -> *mut c_void;
    fn dlopen(filename: *const i8, flag: i32) -> *mut c_void;
}

/// Charge dans le namespace global les bibliotheques hote utiles (libm n'est
/// pas liee par le binaire Rust, donc absente de RTLD_DEFAULT).
fn ensure_host_libs() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let path = b"libm.so.6\0";
        unsafe {
            dlopen(path.as_ptr() as *const i8, 1 | 0x100); // RTLD_LAZY | RTLD_GLOBAL
        }
    });
}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 2;
const MAP_FIXED: i32 = 0x10;
const MAP_ANONYMOUS: i32 = 0x20;
const PAGE: u64 = 0x1000;

const R_X86_64_64: u32 = 1;
const R_X86_64_GLOB_DAT: u32 = 6;
const R_X86_64_JUMP_SLOT: u32 = 7;
const R_X86_64_RELATIVE: u32 = 8;

const PT_LOAD: u32 = 1;

extern "C" {
    fn r4l_missing_stub_c() -> isize;
}

#[derive(Debug, Default)]
pub struct LoadStats {
    pub relocs_applied: usize,
    pub relocs_skipped: usize,
    pub impl_resolved: usize,
    pub host_resolved: usize,
    pub stub_resolved: usize,
    pub impl_symbols: BTreeSet<String>,
    pub host_symbols: BTreeSet<String>,
    pub stub_symbols: BTreeSet<String>,
}

pub struct LoadedLib {
    pub base: *mut u8,
    pub span: usize,
    pub bias: i64,
    pub info: ElfInfo,
    pub stats: LoadStats,
}

fn page_down(x: u64) -> u64 {
    x & !(PAGE - 1)
}
fn page_up(x: u64) -> u64 {
    (x + PAGE - 1) & !(PAGE - 1)
}

fn host_symbol(name: &str) -> Option<usize> {
    let c = CString::new(name).ok()?;
    let p = unsafe { dlsym(std::ptr::null_mut(), c.as_ptr()) };
    if p.is_null() {
        None
    } else {
        Some(p as usize)
    }
}

impl LoadedLib {
    /// Mappe et relogue `path` dans le processus courant.
    /// Le code n'est PAS execute.
    pub fn load(path: &Path) -> Result<LoadedLib, String> {
        ensure_host_libs();
        let bytes = std::fs::read(path).map_err(|e| format!("lecture: {e}"))?;
        let info = ElfInfo::parse(&bytes)?;
        let (lo, hi) = info.load_span().ok_or("aucun PT_LOAD")?;
        let span = (hi - lo) as usize;
        let file = File::open(path).map_err(|e| format!("open: {e}"))?;

        let base = unsafe {
            mmap(
                std::ptr::null_mut(),
                span,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if base == usize::MAX as *mut c_void {
            return Err("mmap reservation a echoue".into());
        }
        let base = base as *mut u8;
        if std::env::var_os("R4L_LOG_BASE").is_some() {
            eprintln!("[r4l:loader] base={:#x} span={:#x} pid={}", base as usize, span, std::process::id());
        }
        crate::stubs::set_main_base(base as usize);
        for p in info.phdrs.iter().filter(|p| p.typ == PT_LOAD && p.memsz > 0) {
            let vaddr = page_down(p.vaddr);
            let filesz = page_up(p.filesz.max(1));
            let memsz = page_up(p.memsz);
            let dst = unsafe { base.add((vaddr - lo) as usize) };
            let mut prot = 0;
            if p.flags & 4 != 0 {
                prot |= PROT_READ;
            }
            if p.flags & 2 != 0 {
                prot |= PROT_WRITE;
            }
            if p.flags & 1 != 0 {
                prot |= PROT_EXEC;
            }
            // mmap fichier pour la partie initialisee
            let map_len = filesz.min(memsz) as usize;
            if map_len > 0 {
                let r = unsafe {
                    mmap(
                        dst as *mut c_void,
                        map_len,
                        prot,
                        MAP_PRIVATE | MAP_FIXED,
                        file.as_raw_fd(),
                        page_down(p.offset) as i64,
                    )
                };
                if r == usize::MAX as *mut c_void {
                    return Err(format!("mmap PT_LOAD a echoue (vaddr {:#x})", p.vaddr));
                }
                // Si l'offset n'est pas aligne sur la page, le noyau applique
                // le decalage via MAP_FIXED ; on suppose p_offset == p_vaddr mod PAGE.
            }
            // Partie .bss (au-dela de filesz)
            if memsz > filesz {
                let bss_addr = unsafe { dst.add(filesz as usize) };
                let r = unsafe {
                    mmap(
                        bss_addr as *mut c_void,
                        (memsz - filesz) as usize,
                        prot | PROT_WRITE,
                        MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED,
                        -1,
                        0,
                    )
                };
                if r == usize::MAX as *mut c_void {
                    return Err("mmap .bss a echoue".into());
                }
            }
        }
        let bias = (base as u64).wrapping_sub(lo) as i64;
        let mut lib = LoadedLib { base, span, bias, info, stats: LoadStats::default() };
        lib.relocate()?;
        if let Ok(spec) = std::env::var("R4L_SCAN_PTR") {
            // Debug : recherche dans l'image chargee les pointeurs vers des
            // variables globales (ex. stockage FFlag) et dump le voisinage.
            for tok in spec.split(',') {
                let Ok(v) = u64::from_str_radix(tok.trim().trim_start_matches("0x"), 16) else { continue };
                let want = (lib.bias as u64).wrapping_add(v);
                let needle = want.to_le_bytes();
                let mut found = 0usize;
                let mut off = 0usize;
                while off + 8 <= lib.span {
                    let p = unsafe { lib.base.add(off) };
                    let mut buf = [0u8; 8];
                    unsafe { std::ptr::copy_nonoverlapping(p, buf.as_mut_ptr(), 8) };
                    if buf == needle {
                        let s0 = off.saturating_sub(48);
                        let s1 = (off + 56).min(lib.span);
                        let mut hexs = String::new();
                        for i in (s0..s1).step_by(8) {
                            let mut b = [0u8; 8];
                            unsafe { std::ptr::copy_nonoverlapping(lib.base.add(i), b.as_mut_ptr(), 8) };
                            hexs.push_str(&format!("+{i:#x}:{:016x} ", u64::from_le_bytes(b)));
                        }
                        eprintln!("[r4l:scan] ref to {tok} at image+{off:#x}: {hexs}");
                        found += 1;
                    }
                    off += 8;
                }
                eprintln!("[r4l:scan] {tok}: {found} refs");
            }
        }
        Ok(lib)
    }

    fn apply_prot(&self) {
        // Restaure les protections RWX par segment (apres avoir ecrit les RELA).
        let (lo, _hi) = match self.info.load_span() {
            Some(v) => v,
            None => return,
        };
        for p in self.info.phdrs.iter().filter(|p| p.typ == PT_LOAD && p.memsz > 0) {
            let mut prot = 0;
            if p.flags & 4 != 0 {
                prot |= PROT_READ;
            }
            if p.flags & 2 != 0 {
                prot |= PROT_WRITE;
            }
            if p.flags & 1 != 0 {
                prot |= PROT_EXEC;
            }
            let vaddr = page_down(p.vaddr);
            let size = page_up(p.memsz) as usize;
            if size > 0 {
                unsafe {
                    mprotect(self.base.add((vaddr - lo) as usize) as *mut c_void, size, prot);
                }
            }
        }
    }

    fn relocate(&mut self) -> Result<(), String> {
        // Le premier passage a mappe les segments avec leurs protections finales.
        // Pour ecrire dans .got/.data nous repassons ces pages en RW+prot d'origine.
        let (lo, _hi) = self.info.load_span().ok_or("pas de PT_LOAD")?;
        for p in self.info.phdrs.iter().filter(|p| p.typ == PT_LOAD && p.memsz > 0) {
            let vaddr = page_down(p.vaddr);
            let size = page_up(p.memsz) as usize;
            let prot = PROT_READ | PROT_WRITE | if p.flags & 1 != 0 { PROT_EXEC } else { 0 };
            unsafe {
                mprotect(self.base.add((vaddr - lo) as usize) as *mut c_void, size, prot);
            }
        }
        let stub = r4l_missing_stub_c as *const () as usize;
        let relas = std::mem::take(&mut self.info.rela);
        for r in &relas {
            let target = (self.bias as u64).wrapping_add(r.offset) as *mut u64;
            match r.typ {
                R_X86_64_RELATIVE => {
                    let v = (self.bias as u64).wrapping_add(r.addend as u64);
                    unsafe { std::ptr::write_unaligned(target, v) };
                    self.stats.relocs_applied += 1;
                }
                R_X86_64_64 | R_X86_64_GLOB_DAT | R_X86_64_JUMP_SLOT => {
                    let name = self.info.sym_names.get(r.sym as usize).cloned().unwrap_or_default();
                    if name.is_empty() {
                        // symbole 0 => S = 0
                        let v = if r.typ == R_X86_64_64 { r.addend as u64 } else { 0 };
                        unsafe { std::ptr::write_unaligned(target, v) };
                        self.stats.relocs_applied += 1;
                        continue;
                    }
                    let sym = match crate::stubs::lookup(&name) {
                        Some(a) => {
                            self.stats.impl_resolved += 1;
                            self.stats.impl_symbols.insert(name.clone());
                            a
                        }
                        None if crate::host_table::contains(&name) => match host_symbol(&name) {
                            Some(a) => {
                                self.stats.host_resolved += 1;
                                self.stats.host_symbols.insert(name.clone());
                                a
                            }
                            None => {
                                self.stats.stub_resolved += 1;
                                self.stats.stub_symbols.insert(name.clone());
                                stub
                            }
                        },
                        None => {
                            self.stats.stub_resolved += 1;
                            self.stats.stub_symbols.insert(name.clone());
                            stub
                        }
                    };
                    let v = if r.typ == R_X86_64_64 {
                        (sym as u64).wrapping_add(r.addend as u64)
                    } else {
                        sym as u64
                    };
                    unsafe { std::ptr::write_unaligned(target, v) };
                    self.stats.relocs_applied += 1;
                }
                _ => {
                    self.stats.relocs_skipped += 1;
                }
            }
        }
        self.info.rela = relas;
        self.apply_prot();
        Ok(())
    }

    /// Adresses des constructeurs a executer apres relocations : DT_INIT puis
    /// les entrees non nulles de DT_INIT_ARRAY.
    pub fn init_functions(&self) -> Vec<usize> {
        let mut v = Vec::new();
        if let Some(init) = self.info.init {
            v.push((self.bias as u64).wrapping_add(init) as usize);
        }
        if let Some((va, size)) = self.info.init_array {
            let n = (size / 8) as usize;
            for i in 0..n {
                let slot = (self.bias as u64).wrapping_add(va + (i as u64) * 8) as *const u64;
                let f = unsafe { std::ptr::read_unaligned(slot) };
                if f != 0 && f != u64::MAX {
                    v.push(f as usize);
                }
            }
        }
        v
    }

    /// Execute les constructeurs ELF. A appeler dans un processus fils si la
    /// bibliotheque n'est pas sure (peut planter).
    pub unsafe fn run_init(&self) -> usize {
        let fns = self.init_functions();
        let trace = std::env::var_os("R4L_TRACE_INIT").is_some();
        for (i, f) in fns.iter().enumerate() {
            if trace {
                eprintln!("[r4l:init] #{i}/{len} @{f:#x}", len = fns.len());
            }
            let func: extern "C" fn() = std::mem::transmute(*f);
            func();
        }
        fns.len()
    }

    /// Adresse d'un symbole exporte par la bibliotheque chargee.
    pub fn export_addr(&self, name: &str) -> Option<usize> {
        self.info
            .export_value(name)
            .map(|v| (self.bias as u64).wrapping_add(v) as usize)
    }

    /// Appelle une fonction exportee `int f(void)`. A n'utiliser que sur des
    /// bibliotheques dont les dependances sont satisfaites.
    pub unsafe fn call_i32(&self, name: &str) -> Option<i32> {
        let addr = self.export_addr(name)?;
        let f: extern "C" fn() -> i32 = std::mem::transmute(addr);
        Some(f())
    }
}
