//! Lecture minimale d'APK (ZIP) sans dependance : EOCD, repertoire central,
//! detection du bloc de signature APK v2+, extraction d'entrees stockees.

use crate::hash::{crc32, sha256_hex};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub csize: u64,
    pub usize: u64,
    pub local_off: u64,
}

#[derive(Debug)]
pub struct Apk {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub entries: Vec<ZipEntry>,
    pub signing_block: bool,
    pub cd_offset: u64,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
impl Apk {
    pub fn open(path: &Path) -> Result<Apk, String> {
        let bytes = fs::read(path).map_err(|e| format!("lecture {}: {e}", path.display()))?;
        // EOCD : scan des 64K derniers octets
        let min = bytes.len().saturating_sub(65557);
        let mut eocd = None;
        let mut i = bytes.len().saturating_sub(22);
        loop {
            if bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
                eocd = Some(i);
                break;
            }
            if i == min {
                break;
            }
            i -= 1;
        }
        let eocd = eocd.ok_or("EOCD introuvable (pas un ZIP/APK)")?;
        let count = u16le(&bytes, eocd + 10) as usize;
        let cd_size = u32le(&bytes, eocd + 12) as u64;
        let cd_off = u32le(&bytes, eocd + 16) as u64;
        if cd_off == 0xffff_ffff || cd_size == 0xffff_ffff {
            return Err("ZIP64 non gere".into());
        }
        let mut entries = Vec::with_capacity(count);
        let mut p = cd_off as usize;
        for _ in 0..count {
            if bytes.get(p..p + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
                return Err(format!("entree CD invalide a l'offset {p}"));
            }
            let method = u16le(&bytes, p + 10);
            let crc = u32le(&bytes, p + 16);
            let csize = u32le(&bytes, p + 20) as u64;
            let usize_ = u32le(&bytes, p + 24) as u64;
            let fnlen = u16le(&bytes, p + 28) as usize;
            let extralen = u16le(&bytes, p + 30) as usize;
            let cmtlen = u16le(&bytes, p + 32) as usize;
            let local_off = u32le(&bytes, p + 42) as u64;
            let name = String::from_utf8_lossy(&bytes[p + 46..p + 46 + fnlen]).into_owned();
            entries.push(ZipEntry { name, method, crc, csize, usize: usize_, local_off });
            p += 46 + fnlen + extralen + cmtlen;
        }
        // Bloc de signature APK : magic "APK Sig Block 42" juste avant le CD
        let signing_block = cd_off >= 16
            && bytes.get(cd_off as usize - 16..cd_off as usize) == Some(b"APK Sig Block 42");
        Ok(Apk { path: path.to_path_buf(), bytes, entries, signing_block, cd_offset: cd_off })
    }

    pub fn sha256(&self) -> String {
        sha256_hex(&self.bytes)
    }

    pub fn abis(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for e in &self.entries {
            if let Some(rest) = e.name.strip_prefix("lib/") {
                if let Some((abi, _)) = rest.split_once('/') {
                    if !v.iter().any(|x| x == abi) {
                        v.push(abi.to_string());
                    }
                }
            }
        }
        v
    }

    pub fn find(&self, name: &str) -> Option<&ZipEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn so_entries(&self) -> Vec<&ZipEntry> {
        self.entries
            .iter()
            .filter(|e| e.name.starts_with("lib/") && e.name.ends_with(".so"))
            .collect()
    }

    /// Extrait une entree. Method 0 = copie directe ; sinon fallback `unzip -p`.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self.find(name).ok_or_else(|| format!("entree absente: {name}"))?;
        if e.method == 0 {
            let lo = e.local_off as usize;
            if self.bytes.get(lo..lo + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
                return Err(format!("en-tete local invalide pour {name}"));
            }
            let fnlen = u16le(&self.bytes, lo + 26) as usize;
            let extralen = u16le(&self.bytes, lo + 28) as usize;
            let start = lo + 30 + fnlen + extralen;
            let end = start + e.csize as usize;
            let data = self
                .bytes
                .get(start..end)
                .ok_or_else(|| format!("tronque: {name}"))?
                .to_vec();
            if crc32(&data) != e.crc {
                return Err(format!("CRC32 invalide pour {name}"));
            }
            Ok(data)
        } else {
            let out = Command::new("unzip")
                .arg("-p")
                .arg(&self.path)
                .arg(name)
                .output()
                .map_err(|er| io::Error::new(io::ErrorKind::Other, er.to_string()))
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!("unzip -p a echoue pour {name}"));
            }
            if crc32(&out.stdout) != e.crc {
                return Err(format!("CRC32 invalide pour {name} (deflate)"));
            }
            Ok(out.stdout)
        }
    }
}

/// Resultat de verification d'un APK.
pub struct VerifyReport {
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub entries: usize,
    pub abis: Vec<String>,
    pub signing_block: bool,
    pub so_count: usize,
}

pub fn verify(path: &Path) -> Result<VerifyReport, String> {
    let apk = Apk::open(path)?;
    Ok(VerifyReport {
        path: path.to_path_buf(),
        sha256: apk.sha256(),
        size: apk.bytes.len() as u64,
        entries: apk.entries.len(),
        abis: apk.abis(),
        signing_block: apk.signing_block,
        so_count: apk.so_entries().len(),
    })
}
