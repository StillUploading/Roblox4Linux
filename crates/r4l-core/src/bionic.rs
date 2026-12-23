//! Classification des symboles importes par `libroblox.so` en familles,
//! pour piloter l'ordre d'implementation du shim bionic.

pub const BIONIC_LIBS: [&str; 10] = [
    "libandroid.so",
    "liblog.so",
    "libOpenMAXAL.so",
    "libmediandk.so",
    "libGLESv2.so",
    "libEGL.so",
    "libOpenSLES.so",
    "libdl.so",
    "libm.so",
    "libc.so",
];

const PREFIXES: &[(&str, &str)] = &[
    ("AAsset", "NDK:AAsset"),
    ("ANativeWindow", "NDK:ANativeWindow"),
    ("AConfiguration", "NDK:AConfiguration"),
    ("ALooper", "NDK:ALooper"),
    ("AInput", "NDK:AInput"),
    ("AImage", "NDK:AImage"),
    ("AMedia", "NDK:AMedia"),
    ("AStorage", "NDK:AStorage"),
    ("ASurface", "NDK:ASurface"),
    ("ASensor", "NDK:ASensor"),
    ("AChoreographer", "NDK:AChoreographer"),
    ("ATrace", "NDK:ATrace"),
    ("ANativeActivity", "NDK:ANativeActivity"),
    ("AMotion", "NDK:AMotion"),
    ("AKey", "NDK:AKey"),
    ("__android_log", "log"),
    ("__system_property", "bionic:props"),
    ("egl", "EGL"),
    ("gl", "GLES"),
    ("JNI", "JNI"),
    ("pthread", "libc:pthread"),
    ("dl", "libdl"),
    ("__cxa", "libc++abi"),
    ("_Z", "libc++(mangled)"),
    ("sig", "libc:signal"),
    ("mem", "libc:string"),
    ("str", "libc:string"),
    ("open", "libc:io"),
    ("read", "libc:io"),
    ("write", "libc:io"),
    ("close", "libc:io"),
    ("fopen", "libc:stdio"),
    ("fread", "libc:stdio"),
    ("fwrite", "libc:stdio"),
    ("printf", "libc:stdio"),
    ("malloc", "libc:alloc"),
    ("free", "libc:alloc"),
    ("calloc", "libc:alloc"),
    ("realloc", "libc:alloc"),
    ("mmap", "libc:mm"),
    ("munmap", "libc:mm"),
    ("mprotect", "libc:mm"),
    ("sysconf", "libc:sys"),
    ("ioctl", "libc:sys"),
    ("sched", "libc:sched"),
    ("clock", "libc:time"),
    ("time", "libc:time"),
    ("gettimeofday", "libc:time"),
    ("nanosleep", "libc:time"),
    ("usleep", "libc:time"),
    ("socket", "libc:net"),
    ("connect", "libc:net"),
    ("recv", "libc:net"),
    ("send", "libc:net"),
    ("poll", "libc:net"),
    ("epoll", "libc:net"),
    ("select", "libc:net"),
    ("getaddrinfo", "libc:net"),
    ("locale", "libc:locale"),
    ("__errno", "libc:errno"),
    ("__stack_chk", "libc:stack"),
    ("__f", "libc:misc"),
    ("__s", "libc:misc"),
];

pub fn classify(name: &str) -> &'static str {
    for (p, fam) in PREFIXES {
        if name.starts_with(p) {
            return fam;
        }
    }
    "other"
}

/// Symboles glibc dont l'ABI est compatible avec bionic (souvent resolus par
/// dlsym sur l'hote). Sert au rapport, pas a la resolution.
pub fn expected_host_compatible(name: &str) -> bool {
    matches!(
        classify(name),
        "libc:string"
            | "libc:alloc"
            | "libc:mm"
            | "libc:time"
            | "libc:errno"
            | "libc:sys"
            | "libc:sched"
            | "libc:signal"
            | "libc:stack"
            | "libc++abi"
            | "libc++(mangled)"
            | "libdl"
            | "libc:net"
            | "libc:locale"
            | "libc:stdio"
            | "libc:misc"
    )
}
