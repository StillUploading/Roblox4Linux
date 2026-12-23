#!/usr/bin/env python3
"""Genere crates/r4l-core/src/host_table.rs : la liste gelee des symboles
importes par libroblox.so qui sont resolus sur l'hote (glibc + libm).

Usage: gen_host_table.py [chemin/vers/libroblox.so]
Sortie: le contenu Rust sur stdout (a rediriger vers host_table.rs).
"""
import ctypes
import struct
import sys
import zipfile


def dyn_imports(data: bytes):
    assert data[:4] == b"\x7fELF"
    e_shoff, = struct.unpack_from("<Q", data, 0x28)
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 0x3A)
    secs = []
    for i in range(e_shnum):
        o = e_shoff + i * e_shentsize
        nm, ty, fl, ad, of, sz, lk, inf, al, es = struct.unpack_from("<IIQQQQIIQQ", data, o)
        secs.append((nm, ty, of, sz))
    def nm(i):
        b = data[secs[e_shstrndx][2] + i:]
        return b[:b.index(b"\0")].decode()
    by = {nm(s[0]): s for s in secs}
    ds, st = by[".dynsym"], by[".dynstr"]
    def s(i):
        b = data[st[2] + i:]
        return b[:b.index(b"\0")].decode()
    out = []
    for i in range(ds[3] // 24):
        n, info, oth, shn, val, sz = struct.unpack_from("<IBBHQQ", data, ds[2] + i * 24)
        if n and shn == 0:
            out.append(s(n))
    return out


def main():
    if len(sys.argv) > 1:
        data = open(sys.argv[1], "rb").read()
    else:
        import os
        apk_dir = os.environ.get("R4L_APK_DIR", os.path.join(os.getcwd(), "apk"))
        apk = os.path.join(apk_dir, "split_config.x86_64.apk")
        data = zipfile.ZipFile(apk).read("lib/x86_64/libroblox.so")
    ctypes.CDLL("libm.so.6", mode=ctypes.RTLD_GLOBAL)
    self = ctypes.CDLL(None)
    names = []
    for n in sorted(set(dyn_imports(data))):
        try:
            getattr(self, n)
            names.append(n)
        except AttributeError:
            pass
    print("//! Genere par scripts/gen_host_table.py — NE PAS EDITER A LA MAIN.")
    print("//! Symboles importes resolus sur l'hote (glibc + libm), tries.")
    print(f"//! Total : {len(names)}")
    print()
    print("pub static HOST_SYMBOLS: &[&str] = &[")
    for n in names:
        print(f'    "{n}",')
    print("];")
    print()
    print("/// Recherche dichotomique dans la table triee.")
    print("pub fn contains(name: &str) -> bool {")
    print("    HOST_SYMBOLS.binary_search(&name).is_ok()")
    print("}")


if __name__ == "__main__":
    main()
