//! Table des symboles bionic implementes par notre shim C (`shim/bionic_shim.c`).
//! Le chargeur les resout en priorite, avant la table hote gelee.

use std::collections::HashMap;
use std::os::raw::c_long;
use std::sync::OnceLock;

extern "C" {
    fn __android_log_write();
    fn __android_log_buf_write();
    fn __android_log_print();
    fn __android_log_assert();
    fn android_set_abort_message();
    fn __system_property_get();
    fn __FD_CLR_chk();
    fn __FD_ISSET_chk();
    fn __FD_SET_chk();
    fn __write_chk();
    fn __gnu_strerror_r();
    fn __errno();
    fn __strchr_chk();
    fn __strlen_chk();
    fn __strncpy_chk2();
    fn __fwrite_chk();
    fn __sendto_chk();
    fn AHardwareBuffer_acquire();
    fn AHardwareBuffer_release();
    fn ZSTD_trace_compress_begin();
    fn ZSTD_trace_compress_end();
    fn ZSTD_trace_decompress_begin();
    fn ZSTD_trace_decompress_end();
    fn __gcov_dump();
    fn __gcov_flush();
    fn r4l_sysconf(c_int: i32) -> c_long;
    static r4l_sF: [[u8; 152]; 3];
    static r4l_stack_chk_guard: usize;
    static r4l_AMEDIAFORMAT_KEY_BIT_RATE: *const u8;
    static r4l_AMEDIAFORMAT_KEY_CHANNEL_COUNT: *const u8;
    static r4l_AMEDIAFORMAT_KEY_COLOR_FORMAT: *const u8;
    static r4l_AMEDIAFORMAT_KEY_FRAME_RATE: *const u8;
    static r4l_AMEDIAFORMAT_KEY_HEIGHT: *const u8;
    static r4l_AMEDIAFORMAT_KEY_I_FRAME_INTERVAL: *const u8;
    static r4l_AMEDIAFORMAT_KEY_MIME: *const u8;
    static r4l_AMEDIAFORMAT_KEY_SAMPLE_RATE: *const u8;
    static r4l_AMEDIAFORMAT_KEY_STRIDE: *const u8;
    static r4l_AMEDIAFORMAT_KEY_WIDTH: *const u8;
    fn r4l_fflush();
    fn r4l_fclose();
    fn r4l_clearerr();
    fn r4l_feof();
    fn r4l_ferror();
    fn r4l_fileno();
    fn r4l_fread();
    fn r4l___fread_chk();
    fn r4l_fwrite();
    fn r4l_fprintf();
    fn r4l_vfprintf();
    fn r4l_fscanf();
    fn r4l_fputc();
    fn r4l_fputs();
    fn r4l_fputwc();
    fn r4l_fgets();
    fn r4l_getc();
    fn r4l_ungetc();
    fn r4l_setvbuf();
    fn r4l_fseek();
    fn r4l_fseeko();
    fn r4l_ftell();
    fn r4l_ftello();
    fn Java_com_roblox_client_purchase_IAPPurchaseManager_nativeFinishPaymentsProtocolPurchaseWithReturn();
    fn AAssetManager_fromJava();
    fn r4l_dl_iterate_phdr();
    fn r4l_set_main_base(base: usize);
    fn r4l_get_main_base() -> usize;
    fn r4l_sigaction();
    fn r4l_sigaltstack();
    fn r4l_sigemptyset();
    fn r4l_sigfillset();
    fn r4l_pthread_sigmask();
    fn r4l_getaddrinfo();
    fn r4l_freeaddrinfo();
    fn r4l_gethostbyname();
    fn r4l_gethostbyname2();
    fn r4l_pthread_attr_init();
    fn r4l_pthread_attr_destroy();
    fn r4l_pthread_attr_setdetachstate();
    fn r4l_pthread_attr_getdetachstate();
    fn r4l_pthread_attr_setstacksize();
    fn r4l_pthread_attr_getstacksize();
    fn r4l_pthread_attr_setstack();
    fn r4l_pthread_attr_getstack();
    fn r4l_pthread_attr_setguardsize();
    fn r4l_pthread_attr_getguardsize();
    fn r4l_pthread_attr_setschedparam();
    fn r4l_pthread_attr_getschedparam();
    fn r4l_pthread_attr_setinheritsched();
    fn r4l_pthread_attr_setschedpolicy();
    fn r4l_pthread_create();
    fn r4l_pthread_getattr_np();
    fn AAssetManager_open();
    fn AAsset_read();
    fn AAsset_seek();
    fn AAsset_getBuffer();
    fn AAsset_getLength();
    fn AAsset_getRemainingLength();
    fn AAsset_openFileDescriptor();
    fn AAsset_close();
    fn ALooper_prepare();
    fn ALooper_forThread();
    fn ALooper_acquire();
    fn ALooper_release();
    fn ALooper_addFd();
    fn ALooper_removeFd();
    fn ALooper_pollOnce();
    fn ALooper_pollAll();
    fn ALooper_wake();
    fn AConfiguration_new();
    fn AConfiguration_delete();
    fn AConfiguration_fromAssetManager();
    fn AConfiguration_copy();
    fn AConfiguration_getLanguage();
    fn AConfiguration_getCountry();
    fn AConfiguration_getOrientation();
    fn AConfiguration_getTouchscreen();
    fn AConfiguration_getDensity();
    fn AConfiguration_getKeyboard();
    fn AConfiguration_getNavigation();
    fn AConfiguration_getInputFlags();
    fn AConfiguration_getScreenSize();
    fn AConfiguration_getScreenLong();
    fn AConfiguration_getScreenLayout();
    fn AConfiguration_getUiMode();
    fn AConfiguration_getSmallestScreenWidthDp();
    fn AConfiguration_getScreenWidthDp();
    fn AConfiguration_getScreenHeightDp();
    fn AConfiguration_getSdkVersion();
    fn AConfiguration_getNavHidden();
    fn AConfiguration_getColorMode();
    fn AConfiguration_setOrientation();
    fn AConfiguration_setTouchscreen();
    fn AConfiguration_setDensity();
    fn AConfiguration_setKeyboard();
    fn AConfiguration_setNavigation();
    fn AConfiguration_setScreenSize();
    fn AConfiguration_setScreenLong();
    fn AConfiguration_setUiMode();
    fn AConfiguration_setSmallestScreenWidthDp();
    fn AConfiguration_setScreenWidthDp();
    fn AConfiguration_setScreenHeightDp();
    fn AConfiguration_setSdkVersion();
    fn AConfiguration_setNavHidden();
    fn AConfiguration_setLanguage();
    fn AConfiguration_setCountry();
    fn AConfiguration_diff();
    fn AConfiguration_match();
    fn AConfiguration_dump();
    fn AConfiguration_hasConfigChanged();
    fn ANativeWindow_acquire();
    fn ANativeWindow_release();
    fn ANativeWindow_fromSurface();
    fn ANativeWindow_getWidth();
    fn ANativeWindow_getHeight();
    fn ANativeWindow_getFormat();
    fn ANativeWindow_setBuffersGeometry();
}

static TABLE: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();

extern "C" {
    fn r4l_gfx_lookup(name: *const std::os::raw::c_char) -> usize;
}

/// Adresse de l'implementation shim pour `name`, si elle existe.
pub fn set_main_base(base: usize) {
    unsafe { r4l_set_main_base(base) };
}

pub fn main_base() -> usize {
    unsafe { r4l_get_main_base() }
}

pub fn lookup(name: &str) -> Option<usize> {
    let t = TABLE.get_or_init(|| {
        let mut m = HashMap::new();
        macro_rules! reg {
            ($n:ident) => {
                m.insert(stringify!($n), $n as *const () as usize);
            };
        }
        reg!(__android_log_write);
        reg!(__android_log_buf_write);
        reg!(__android_log_print);
        reg!(__android_log_assert);
        reg!(android_set_abort_message);
        reg!(__system_property_get);
        reg!(__FD_CLR_chk);
        reg!(__FD_ISSET_chk);
        reg!(__FD_SET_chk);
        reg!(__write_chk);
        reg!(__gnu_strerror_r);
        reg!(__errno);
        reg!(__strchr_chk);
        reg!(__strlen_chk);
        reg!(__strncpy_chk2);
        reg!(__fwrite_chk);
        reg!(__sendto_chk);
        reg!(AHardwareBuffer_acquire);
        reg!(AHardwareBuffer_release);
        reg!(ZSTD_trace_compress_begin);
        reg!(ZSTD_trace_compress_end);
        reg!(ZSTD_trace_decompress_begin);
        reg!(ZSTD_trace_decompress_end);
        reg!(__gcov_dump);
        reg!(__gcov_flush);
        reg!(AAssetManager_fromJava);
        m.insert("dl_iterate_phdr", r4l_dl_iterate_phdr as *const () as usize);
        reg!(AAssetManager_open);
        reg!(AAsset_read);
        reg!(AAsset_seek);
        reg!(AAsset_getBuffer);
        reg!(AAsset_getLength);
        reg!(AAsset_getRemainingLength);
        reg!(AAsset_openFileDescriptor);
        reg!(AAsset_close);
        reg!(ALooper_prepare);
        reg!(ALooper_forThread);
        reg!(ALooper_acquire);
        reg!(ALooper_release);
        reg!(ALooper_addFd);
        reg!(ALooper_removeFd);
        reg!(ALooper_pollOnce);
        reg!(ALooper_pollAll);
        reg!(ALooper_wake);
        reg!(AConfiguration_new);
        reg!(AConfiguration_delete);
        reg!(AConfiguration_fromAssetManager);
        reg!(AConfiguration_copy);
        reg!(AConfiguration_getLanguage);
        reg!(AConfiguration_getCountry);
        reg!(AConfiguration_getOrientation);
        reg!(AConfiguration_getTouchscreen);
        reg!(AConfiguration_getDensity);
        reg!(AConfiguration_getKeyboard);
        reg!(AConfiguration_getNavigation);
        reg!(AConfiguration_getInputFlags);
        reg!(AConfiguration_getScreenSize);
        reg!(AConfiguration_getScreenLong);
        reg!(AConfiguration_getScreenLayout);
        reg!(AConfiguration_getUiMode);
        reg!(AConfiguration_getSmallestScreenWidthDp);
        reg!(AConfiguration_getScreenWidthDp);
        reg!(AConfiguration_getScreenHeightDp);
        reg!(AConfiguration_getSdkVersion);
        reg!(AConfiguration_getNavHidden);
        reg!(AConfiguration_getColorMode);
        reg!(AConfiguration_setOrientation);
        reg!(AConfiguration_setTouchscreen);
        reg!(AConfiguration_setDensity);
        reg!(AConfiguration_setKeyboard);
        reg!(AConfiguration_setNavigation);
        reg!(AConfiguration_setScreenSize);
        reg!(AConfiguration_setScreenLong);
        reg!(AConfiguration_setUiMode);
        reg!(AConfiguration_setSmallestScreenWidthDp);
        reg!(AConfiguration_setScreenWidthDp);
        reg!(AConfiguration_setScreenHeightDp);
        reg!(AConfiguration_setSdkVersion);
        reg!(AConfiguration_setNavHidden);
        reg!(AConfiguration_setLanguage);
        reg!(AConfiguration_setCountry);
        reg!(AConfiguration_diff);
        reg!(AConfiguration_match);
        reg!(AConfiguration_dump);
        reg!(AConfiguration_hasConfigChanged);
        reg!(ANativeWindow_acquire);
        reg!(ANativeWindow_release);
        reg!(ANativeWindow_fromSurface);
        reg!(ANativeWindow_getWidth);
        reg!(ANativeWindow_getHeight);
        reg!(ANativeWindow_getFormat);
        reg!(ANativeWindow_setBuffersGeometry);
        m.insert("sysconf", r4l_sysconf as *const () as usize);
        m.insert("__sF", unsafe { &r4l_sF as *const _ as usize });
        macro_rules! data_sym {
            ($name:literal, $var:ident) => {
                m.insert($name, unsafe { &$var as *const _ as usize });
            };
        }
        data_sym!("__stack_chk_guard", r4l_stack_chk_guard);
        data_sym!("AMEDIAFORMAT_KEY_BIT_RATE", r4l_AMEDIAFORMAT_KEY_BIT_RATE);
        data_sym!("AMEDIAFORMAT_KEY_CHANNEL_COUNT", r4l_AMEDIAFORMAT_KEY_CHANNEL_COUNT);
        data_sym!("AMEDIAFORMAT_KEY_COLOR_FORMAT", r4l_AMEDIAFORMAT_KEY_COLOR_FORMAT);
        data_sym!("AMEDIAFORMAT_KEY_FRAME_RATE", r4l_AMEDIAFORMAT_KEY_FRAME_RATE);
        data_sym!("AMEDIAFORMAT_KEY_HEIGHT", r4l_AMEDIAFORMAT_KEY_HEIGHT);
        data_sym!("AMEDIAFORMAT_KEY_I_FRAME_INTERVAL", r4l_AMEDIAFORMAT_KEY_I_FRAME_INTERVAL);
        data_sym!("AMEDIAFORMAT_KEY_MIME", r4l_AMEDIAFORMAT_KEY_MIME);
        data_sym!("AMEDIAFORMAT_KEY_SAMPLE_RATE", r4l_AMEDIAFORMAT_KEY_SAMPLE_RATE);
        data_sym!("AMEDIAFORMAT_KEY_STRIDE", r4l_AMEDIAFORMAT_KEY_STRIDE);
        data_sym!("AMEDIAFORMAT_KEY_WIDTH", r4l_AMEDIAFORMAT_KEY_WIDTH);
        macro_rules! alias {
            ($name:literal, $f:ident) => {
                m.insert($name, $f as *const () as usize);
            };
        }
        alias!("pthread_attr_init", r4l_pthread_attr_init);
        alias!("pthread_attr_destroy", r4l_pthread_attr_destroy);
        alias!("pthread_attr_setdetachstate", r4l_pthread_attr_setdetachstate);
        alias!("pthread_attr_getdetachstate", r4l_pthread_attr_getdetachstate);
        alias!("pthread_attr_setstacksize", r4l_pthread_attr_setstacksize);
        alias!("pthread_attr_getstacksize", r4l_pthread_attr_getstacksize);
        alias!("pthread_attr_setstack", r4l_pthread_attr_setstack);
        alias!("pthread_attr_getstack", r4l_pthread_attr_getstack);
        alias!("pthread_attr_setguardsize", r4l_pthread_attr_setguardsize);
        alias!("pthread_attr_getguardsize", r4l_pthread_attr_getguardsize);
        alias!("pthread_attr_setschedparam", r4l_pthread_attr_setschedparam);
        alias!("pthread_attr_getschedparam", r4l_pthread_attr_getschedparam);
        alias!("pthread_attr_setinheritsched", r4l_pthread_attr_setinheritsched);
        alias!("pthread_attr_setschedpolicy", r4l_pthread_attr_setschedpolicy);
        alias!("pthread_create", r4l_pthread_create);
        alias!("pthread_getattr_np", r4l_pthread_getattr_np);
        alias!("sigaction", r4l_sigaction);
        alias!("sigaltstack", r4l_sigaltstack);
        alias!("sigemptyset", r4l_sigemptyset);
        alias!("sigfillset", r4l_sigfillset);
        alias!("pthread_sigmask", r4l_pthread_sigmask);
        alias!("getaddrinfo", r4l_getaddrinfo);
        alias!("freeaddrinfo", r4l_freeaddrinfo);
        alias!("gethostbyname", r4l_gethostbyname);
        alias!("gethostbyname2", r4l_gethostbyname2);
        alias!("fflush", r4l_fflush);
        alias!("fclose", r4l_fclose);
        alias!("clearerr", r4l_clearerr);
        alias!("feof", r4l_feof);
        alias!("ferror", r4l_ferror);
        alias!("fileno", r4l_fileno);
        alias!("fread", r4l_fread);
        alias!("__fread_chk", r4l___fread_chk);
        alias!("fwrite", r4l_fwrite);
        alias!("fprintf", r4l_fprintf);
        alias!("vfprintf", r4l_vfprintf);
        alias!("fscanf", r4l_fscanf);
        alias!("fputc", r4l_fputc);
        alias!("fputs", r4l_fputs);
        alias!("fputwc", r4l_fputwc);
        alias!("fgets", r4l_fgets);
        alias!("getc", r4l_getc);
        alias!("ungetc", r4l_ungetc);
        alias!("setvbuf", r4l_setvbuf);
        alias!("fseek", r4l_fseek);
        alias!("fseeko", r4l_fseeko);
        alias!("ftell", r4l_ftell);
        alias!("ftello", r4l_ftello);
        reg!(Java_com_roblox_client_purchase_IAPPurchaseManager_nativeFinishPaymentsProtocolPurchaseWithReturn);
        m
    });
    if let Some(a) = t.get(name) {
        return Some(*a);
    }
    // Pont EGL/GLESv2 -> hote (Mesa/X11) dans shim/egl_gles_shim.c.
    if name.starts_with("egl") || name.starts_with("gl") {
        if let Ok(c) = std::ffi::CString::new(name) {
            let p = unsafe { r4l_gfx_lookup(c.as_ptr()) } as usize;
            if p != 0 {
                return Some(p);
            }
        }
    }
    None
}

/// Liste des symboles implementes par le shim (pour les rapports).
pub fn known() -> &'static [&'static str] {
    KNOWN
}

const KNOWN: &[&str] = &[
    "__android_log_write",
    "__android_log_buf_write",
    "__android_log_print",
    "__android_log_assert",
    "android_set_abort_message",
    "__system_property_get",
    "__FD_CLR_chk",
    "__FD_ISSET_chk",
    "__FD_SET_chk",
    "__write_chk",
    "__gnu_strerror_r",
    "__errno",
    "__strchr_chk",
    "__strlen_chk",
    "__strncpy_chk2",
    "__fwrite_chk",
    "__sendto_chk",
    "AHardwareBuffer_acquire",
    "AHardwareBuffer_release",
    "ZSTD_trace_compress_begin",
    "ZSTD_trace_compress_end",
    "ZSTD_trace_decompress_begin",
    "ZSTD_trace_decompress_end",
    "__gcov_dump",
    "__gcov_flush",
    "pthread_attr_init",
    "pthread_attr_destroy",
    "pthread_attr_setdetachstate",
    "pthread_attr_getdetachstate",
    "pthread_attr_setstacksize",
    "pthread_attr_getstacksize",
    "pthread_attr_setstack",
    "pthread_attr_getstack",
    "pthread_attr_setguardsize",
    "pthread_attr_getguardsize",
    "pthread_attr_setschedparam",
    "pthread_attr_getschedparam",
    "pthread_attr_setinheritsched",
    "pthread_attr_setschedpolicy",
    "pthread_create",
    "pthread_getattr_np",
    "sigaction",
    "sigaltstack",
    "sigemptyset",
    "sigfillset",
    "pthread_sigmask",
    "sysconf",
    "__sF",
    "__stack_chk_guard",
    "AMEDIAFORMAT_KEY_BIT_RATE",
    "AMEDIAFORMAT_KEY_CHANNEL_COUNT",
    "AMEDIAFORMAT_KEY_COLOR_FORMAT",
    "AMEDIAFORMAT_KEY_FRAME_RATE",
    "AMEDIAFORMAT_KEY_HEIGHT",
    "AMEDIAFORMAT_KEY_I_FRAME_INTERVAL",
    "AMEDIAFORMAT_KEY_MIME",
    "AMEDIAFORMAT_KEY_SAMPLE_RATE",
    "AMEDIAFORMAT_KEY_STRIDE",
    "AMEDIAFORMAT_KEY_WIDTH",
    "fflush",
    "fclose",
    "clearerr",
    "feof",
    "ferror",
    "fileno",
    "fread",
    "__fread_chk",
    "fwrite",
    "fprintf",
    "vfprintf",
    "fscanf",
    "fputc",
    "fputs",
    "fputwc",
    "fgets",
    "getc",
    "ungetc",
    "setvbuf",
    "fseek",
    "fseeko",
    "ftell",
    "ftello",
    "Java_com_roblox_client_purchase_IAPPurchaseManager_nativeFinishPaymentsProtocolPurchaseWithReturn",
    "AAssetManager_fromJava",
    "AAssetManager_open",
    "AAsset_read",
    "AAsset_seek",
    "AAsset_getBuffer",
    "AAsset_getLength",
    "AAsset_getRemainingLength",
    "AAsset_openFileDescriptor",
    "AAsset_close",
    "ALooper_prepare",
    "ALooper_forThread",
    "ALooper_acquire",
    "ALooper_release",
    "ALooper_addFd",
    "ALooper_removeFd",
    "ALooper_pollOnce",
    "ALooper_pollAll",
    "ALooper_wake",
    "AConfiguration_new",
    "AConfiguration_delete",
    "AConfiguration_fromAssetManager",
    "AConfiguration_copy",
    "AConfiguration_getLanguage",
    "AConfiguration_getCountry",
    "AConfiguration_getOrientation",
    "AConfiguration_getTouchscreen",
    "AConfiguration_getDensity",
    "AConfiguration_getKeyboard",
    "AConfiguration_getNavigation",
    "AConfiguration_getInputFlags",
    "AConfiguration_getScreenSize",
    "AConfiguration_getScreenLong",
    "AConfiguration_getScreenLayout",
    "AConfiguration_getUiMode",
    "AConfiguration_getSmallestScreenWidthDp",
    "AConfiguration_getScreenWidthDp",
    "AConfiguration_getScreenHeightDp",
    "AConfiguration_getSdkVersion",
    "AConfiguration_getNavHidden",
    "AConfiguration_getColorMode",
    "AConfiguration_setOrientation",
    "AConfiguration_setTouchscreen",
    "AConfiguration_setDensity",
    "AConfiguration_setKeyboard",
    "AConfiguration_setNavigation",
    "AConfiguration_setScreenSize",
    "AConfiguration_setScreenLong",
    "AConfiguration_setUiMode",
    "AConfiguration_setSmallestScreenWidthDp",
    "AConfiguration_setScreenWidthDp",
    "AConfiguration_setScreenHeightDp",
    "AConfiguration_setSdkVersion",
    "AConfiguration_setNavHidden",
    "AConfiguration_setLanguage",
    "AConfiguration_setCountry",
    "AConfiguration_diff",
    "AConfiguration_match",
    "AConfiguration_dump",
    "AConfiguration_hasConfigChanged",
    "ANativeWindow_acquire",
    "ANativeWindow_release",
    "ANativeWindow_fromSurface",
    "ANativeWindow_getWidth",
    "ANativeWindow_getHeight",
    "ANativeWindow_getFormat",
    "ANativeWindow_setBuffersGeometry",
];
