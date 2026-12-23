//! Parseur ELF64 x86_64 base sur les program headers uniquement (compatible
//! binaires sans section headers) : PT_LOAD, PT_DYNAMIC, DT_NEEDED,
//! symboles dynamiques et tables RELA.

#[derive(Debug, Clone, Copy)]
pub struct Phdr {
    pub typ: u32,
    pub flags: u32,
    pub offset: u64,
    pub vaddr: u64,
    pub filesz: u64,
    pub memsz: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Rela {
    pub offset: u64,
    pub sym: u32,
    pub typ: u32,
    pub addend: i64,
}

#[derive(Debug, Default)]
pub struct ElfInfo {
    pub phdrs: Vec<Phdr>,
    pub needed: Vec<String>,
    /// Symboles dynamiques non definis (shndx == 0).
    pub undefined: Vec<String>,
    /// Symboles definis (nom, st_value).
    pub exports: Vec<(String, u64)>,
    pub rela: Vec<Rela>,
    /// Nom par index de .dynsym (vide si sans nom).
    pub sym_names: Vec<String>,
    pub has_hash: bool,
    pub has_gnu_hash: bool,
    /// DT_INIT (0x0 si absent)
    pub init: Option<u64>,
    /// DT_INIT_ARRAY : (adresse virtuelle, taille en octets)
    pub init_array: Option<(u64, u64)>,
}

/// Decodeur SLEB128 (curseur).
struct Sleb<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Sleb<'a> {
    fn next(&mut self) -> Option<i64> {
        let mut result: i64 = 0;
        let mut shift: u32 = 0;
        loop {
            if self.p >= self.b.len() || shift > 63 {
                return None;
            }
            let byte = self.b[self.p];
            self.p += 1;
            result |= ((byte & 0x7f) as i64).wrapping_shl(shift);
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < 64 && (byte & 0x40) != 0 {
                    result |= (-1i64).wrapping_shl(shift);
                }
                return Some(result);
            }
        }
    }
}

/// Decode une table `DT_ANDROID_RELA` (relocations compactees facon APS2).
/// Algorithme : bionic `for_all_packed_relocs` (linker_reloc_iterators.h).
pub fn decode_android_rela(data: &[u8]) -> Result<Vec<Rela>, String> {
    const GROUPED_BY_INFO: i64 = 1;
    const GROUPED_BY_OFFSET_DELTA: i64 = 2;
    const GROUPED_BY_ADDEND: i64 = 4;
    const HAS_ADDEND: i64 = 8;

    // L'en-tete de section est le magic "APS2" suivi du flux SLEB128.
    if data.len() < 4 || &data[0..4] != b"APS2" {
        return Err("android.rela: missing APS2 magic".into());
    }
    let mut d = Sleb { b: &data[4..], p: 0 };
    let mut nxt = || d.next().ok_or_else(|| "android.rela: flux SLEB128 tronque".to_string());
    let num_relocs = nxt()? as u64 as usize;
    let mut r_offset = nxt()? as u64;
    let mut r_info: u64 = 0;
    let mut r_addend: i64 = 0;
    let mut out = Vec::with_capacity(num_relocs);
    let mut idx = 0usize;
    while idx < num_relocs {
        let group_size = nxt()? as usize;
        let group_flags = nxt()?;
        let mut group_delta: u64 = 0;
        if group_flags & GROUPED_BY_OFFSET_DELTA != 0 {
            group_delta = nxt()? as u64;
        }
        if group_flags & GROUPED_BY_INFO != 0 {
            r_info = nxt()? as u64;
        }
        let gf = group_flags & (HAS_ADDEND | GROUPED_BY_ADDEND);
        if gf == HAS_ADDEND | GROUPED_BY_ADDEND {
            r_addend = r_addend.wrapping_add(nxt()?);
        } else if gf != HAS_ADDEND {
            r_addend = 0;
        }
        for _ in 0..group_size {
            if group_flags & GROUPED_BY_OFFSET_DELTA != 0 {
                r_offset = r_offset.wrapping_add(group_delta);
            } else {
                r_offset = r_offset.wrapping_add(nxt()? as u64);
            }
            if group_flags & GROUPED_BY_INFO == 0 {
                r_info = nxt()? as u64;
            }
            if gf == HAS_ADDEND {
                r_addend = r_addend.wrapping_add(nxt()?);
            }
            out.push(Rela {
                offset: r_offset,
                sym: (r_info >> 32) as u32,
                typ: (r_info & 0xffff_ffff) as u32,
                addend: r_addend,
            });
        }
        idx += group_size;
        if group_size == 0 {
            break;
        }
    }
    Ok(out)
}

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_PLTRELSZ: i64 = 2;
const DT_HASH: i64 = 4;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
const DT_RELAENT: i64 = 9;
const DT_INIT: i64 = 12;
const DT_PLTREL: i64 = 20;
const DT_JMPREL: i64 = 23;
const DT_INIT_ARRAY: i64 = 25;
const DT_INIT_ARRAYSZ: i64 = 27;
/// Relocations compactees Android (format SLEB128 groupe), cf.
/// bionic/linker/linker_reloc_iterators.h
const DT_ANDROID_RELA: i64 = 0x60000011;
const DT_ANDROID_RELASZ: i64 = 0x60000012;
const DT_GNU_HASH: i64 = 0x6ffffef5;

fn rd_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rd_u64(b: &[u8], o: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(a)
}
fn rd_i64(b: &[u8], o: usize) -> i64 {
    rd_u64(b, o) as i64
}

fn cstr(b: &[u8], off: usize) -> String {
    if off >= b.len() {
        return String::new();
    }
    let end = b[off..].iter().position(|&c| c == 0).unwrap_or(b.len() - off);
    String::from_utf8_lossy(&b[off..off + end]).into_owned()
}

impl ElfInfo {
    pub fn parse(b: &[u8]) -> Result<ElfInfo, String> {
        if b.len() < 64 || &b[0..4] != b"\x7fELF" {
            return Err("not an ELF file".into());
        }
        if b[4] != 2 || b[5] != 1 {
            return Err("ELF is not 64-bit little-endian".into());
        }
        let e_type = rd_u16(b, 16);
        let e_machine = rd_u16(b, 18);
        if e_machine != 62 {
            return Err(format!("ELF machine {e_machine} != x86_64 (62)"));
        }
        let _ = e_type;
        let e_phoff = rd_u64(b, 32) as usize;
        let e_phentsize = rd_u16(b, 54) as usize;
        let e_phnum = rd_u16(b, 56) as usize;
        let mut info = ElfInfo::default();
        for i in 0..e_phnum {
            let o = e_phoff + i * e_phentsize;
            if o + 56 > b.len() {
                break;
            }
            let typ = rd_u32(b, o);
            let flags = rd_u32(b, o + 4);
            let offset = rd_u64(b, o + 8);
            let vaddr = rd_u64(b, o + 16);
            let filesz = rd_u64(b, o + 32);
            let memsz = rd_u64(b, o + 40);
            info.phdrs.push(Phdr { typ, flags, offset, vaddr, filesz, memsz });
        }
        let dyn_ph = info
            .phdrs
            .iter()
            .find(|p| p.typ == PT_DYNAMIC)
            .ok_or("PT_DYNAMIC missing")?;
        let dyn_off = dyn_ph.offset as usize;
        let dyn_sz = dyn_ph.filesz as usize;
        let mut tags: Vec<(i64, u64)> = Vec::new();
        let mut o = dyn_off;
        while o + 16 <= dyn_off + dyn_sz && o + 16 <= b.len() {
            let t = rd_i64(b, o);
            let v = rd_u64(b, o + 8);
            if t == DT_NULL {
                break;
            }
            tags.push((t, v));
            o += 16;
        }
        let vaddr_to_off = |va: u64| -> Option<usize> {
            for p in &info.phdrs {
                if p.typ == PT_LOAD && va >= p.vaddr && va < p.vaddr + p.filesz {
                    return Some((p.offset + (va - p.vaddr)) as usize);
                }
            }
            None
        };
        let get = |t: i64| -> Option<u64> { tags.iter().find(|x| x.0 == t).map(|x| x.1) };
        let strtab = get(DT_STRTAB).and_then(vaddr_to_off).ok_or("DT_STRTAB not found")?;
        let symtab = get(DT_SYMTAB).and_then(vaddr_to_off).ok_or("DT_SYMTAB not found")?;
        for (t, v) in &tags {
            if *t == DT_NEEDED {
                info.needed.push(cstr(b, strtab + *v as usize));
            }
        }
        info.has_hash = get(DT_HASH).is_some();
        info.has_gnu_hash = get(DT_GNU_HASH).is_some();
        info.init = get(DT_INIT).filter(|v| *v != 0);
        if let Some(ia) = get(DT_INIT_ARRAY) {
            info.init_array = Some((ia, get(DT_INIT_ARRAYSZ).unwrap_or(0)));
        }

        // Nombre d'entrees .dynsym : DT_HASH.nchain de preference.
        let nsyms: usize = if let Some(h) = get(DT_HASH).and_then(vaddr_to_off) {
            if h + 8 <= b.len() {
                rd_u32(b, h + 4) as usize
            } else {
                0
            }
        } else {
            // Fallback : section headers si presents
            let shoff = rd_u64(b, 40) as usize;
            let shentsize = rd_u16(b, 58) as usize;
            let shnum = rd_u16(b, 60) as usize;
            let mut n = 0;
            for i in 0..shnum {
                let so = shoff + i * shentsize;
                if so + 40 > b.len() {
                    break;
                }
                if rd_u32(b, so + 4) == 11 {
                    // SHT_DYNSYM
                    n = (rd_u64(b, so + 32) / 24) as usize;
                    break;
                }
            }
            n
        };

        let mut symval: Vec<u64> = Vec::with_capacity(nsyms);
        for i in 0..nsyms {
            let so = symtab + i * 24;
            if so + 24 > b.len() {
                break;
            }
            let name_off = rd_u32(b, so) as usize;
            let shndx = rd_u16(b, so + 6);
            let value = rd_u64(b, so + 8);
            let name = if name_off == 0 { String::new() } else { cstr(b, strtab + name_off) };
            if shndx == 0 {
                if !name.is_empty() {
                    info.undefined.push(name.clone());
                }
            } else if !name.is_empty() {
                info.exports.push((name.clone(), value));
            }
            info.sym_names.push(name);
            symval.push(value);
        }

        let mut read_rela = |off: usize, sz: usize, ent: usize| {
            if ent < 24 {
                return;
            }
            let mut k = 0;
            while k + 24 <= sz && off + k + 24 <= b.len() {
                let r_offset = rd_u64(b, off + k);
                let r_info = rd_u64(b, off + k + 8);
                let r_addend = rd_i64(b, off + k + 16);
                info.rela.push(Rela {
                    offset: r_offset,
                    sym: (r_info >> 32) as u32,
                    typ: (r_info & 0xffff_ffff) as u32,
                    addend: r_addend,
                });
                k += ent;
            }
        };
        let relaent = get(DT_RELAENT).unwrap_or(24) as usize;
        if let (Some(ra), Some(rsz)) = (get(DT_RELA), get(DT_RELASZ)) {
            if let Some(off) = vaddr_to_off(ra) {
                read_rela(off, rsz as usize, relaent);
            }
        }
        if let (Some(jp), Some(jsz)) = (get(DT_JMPREL), get(DT_PLTRELSZ)) {
            let pltrel = get(DT_PLTREL).unwrap_or(7);
            if pltrel == 7 {
                if let Some(off) = vaddr_to_off(jp) {
                    read_rela(off, jsz as usize, 24);
                }
            }
        }
        if let (Some(ava), Some(asz)) = (get(DT_ANDROID_RELA), get(DT_ANDROID_RELASZ)) {
            let off = vaddr_to_off(ava).ok_or("DT_ANDROID_RELA hors segment")?;
            let end = (off + asz as usize).min(b.len());
            let mut packed = decode_android_rela(&b[off..end])?;
            info.rela.append(&mut packed);
        }
        Ok(info)
    }

    pub fn export_value(&self, name: &str) -> Option<u64> {
        self.exports.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    pub fn load_span(&self) -> Option<(u64, u64)> {
        let mut lo = u64::MAX;
        let mut hi = 0u64;
        for p in &self.phdrs {
            if p.typ == PT_LOAD && p.memsz > 0 {
                lo = lo.min(p.vaddr & !0xfff);
                hi = hi.max((p.vaddr + p.memsz + 0xfff) & !0xfff);
            }
        }
        if lo == u64::MAX {
            None
        } else {
            Some((lo, hi))
        }
    }
}
