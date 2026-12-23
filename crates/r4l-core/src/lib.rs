//! r4l-core : briques de base d'un runtime Roblox Android x86_64 sur Linux.
//!
//! M1 : verification d'APK, lecture ELF64 (program headers uniquement),
//! chargeur ELF64 avec relocations x86_64 et resolution de symboles via un
//! "shim" bionic (host glibc + stubs).

pub mod apk;
pub mod bionic;
pub mod elf;
pub mod hash;
pub mod host_table;
pub mod jni;
pub mod loader;
pub mod stubs;
