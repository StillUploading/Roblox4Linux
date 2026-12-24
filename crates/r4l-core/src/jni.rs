//! Pont JNI minimal (M2) : un `JavaVM` et un `JNIEnv` factices, instrumentes,
//! permettant d'appeler `JNI_OnLoad(vm, reserved)` de `libroblox.so` dans un
//! processus fils et d'observer ce que le moteur demande a la JVM.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
// Payload de flags complet valide (client Android x86_64, 2.745.1142)
// avec DFIntAndroidDeprecationPhase=0 pour eviter l'ecran de mise a jour.
const DEFAULT_CLIENT_SETTINGS: &str = include_str!("../../../config/flags_full_phase0.json");

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[repr(C)]
struct Interface {
    functions: *const *const c_void,
}

const JNI_OK: i32 = 0;
const JNI_VERSION_1_6: i32 = 0x0001_0006;
const ENV_TABLE_LEN: usize = 251;
const VM_TABLE_LEN: usize = 8;

static LOG_COUNT: AtomicUsize = AtomicUsize::new(0);
static HANDLE_SEQ: AtomicUsize = AtomicUsize::new(0x1000);
static ENV_FUNCS: OnceLock<Vec<usize>> = OnceLock::new();
static VM_FUNCS: OnceLock<Vec<usize>> = OnceLock::new();
thread_local! {
    /// Un `JNIEnv` distinct par thread, comme ART : Roblox remplace
    /// `env->functions` par sa propre table de wrappers (par thread).
    static ENV_OBJ: Cell<usize> = const { Cell::new(0) };
}
static VM_OBJ: OnceLock<usize> = OnceLock::new();

#[derive(Clone)]
struct MethodInfo {
    class: String,
    name: String,
    sig: String,
}

#[derive(Clone)]
struct FieldInfo {
    class: String,
    name: String,
    sig: String,
}

static CLASSES: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
static METHODS: OnceLock<Mutex<HashMap<usize, MethodInfo>>> = OnceLock::new();
static STRINGS: OnceLock<Mutex<HashMap<usize, Vec<u8>>>> = OnceLock::new();
static OBJECT_CLASSES: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
static FIELDS: OnceLock<Mutex<HashMap<usize, FieldInfo>>> = OnceLock::new();
static NATIVES: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static DIRECT_BUFFERS: OnceLock<Mutex<HashMap<usize, (usize, i64)>>> = OnceLock::new();
static ARRAYS: OnceLock<Mutex<HashMap<usize, Vec<u8>>>> = OnceLock::new();
// References locales/globales simulees : un handle n'existe que s'il est
// reference. Les handles "pinned" (crees par r4l et passes au moteur) ne
// figurent pas dans REF_COUNTS et ne sont jamais liberes par DeleteLocalRef.
static REF_COUNTS: OnceLock<Mutex<HashMap<usize, u32>>> = OnceLock::new();
static CLASS_HANDLES: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static METHOD_IDS: OnceLock<Mutex<HashMap<(String, String, String), usize>>> = OnceLock::new();
static FIELD_IDS: OnceLock<Mutex<HashMap<(String, String, String), usize>>> = OnceLock::new();
static DELETE_LOCAL_COUNT: AtomicUsize = AtomicUsize::new(0);
static DELETE_GLOBAL_COUNT: AtomicUsize = AtomicUsize::new(0);
static POP_FRAME_COUNT: AtomicUsize = AtomicUsize::new(0);
static NEW_GLOBAL_COUNT: AtomicUsize = AtomicUsize::new(0);
// Evite d'ecrire les cookies (jetons de session) dans les logs quand le pont
// JNI cree une chaine a partir de la sortie de nativeGetCookiesInNetscapeFormat.
static COOKIE_LOG_SENSITIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
// Demande d'arret propre (SIGINT/SIGTERM/SIGHUP) : permet de sauvegarder les
// cookies rafraichis avant de quitter.
static STOP_SIGNAL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

extern "C" fn r4l_signal_stop(_sig: i32) {
    STOP_SIGNAL.store(true, Ordering::SeqCst);
}
static AUDIO: OnceLock<Mutex<Option<AudioSink>>> = OnceLock::new();
// Etat du champ texte actif (id natif du TextBox + contenu simule).
static TEXTBOX: OnceLock<Mutex<(u64, String)>> = OnceLock::new();
fn textbox() -> &'static Mutex<(u64, String)> {
    TEXTBOX.get_or_init(|| Mutex::new((0, String::new())))
}

#[derive(Clone, Copy)]
struct TextBoxInfo {
    x: f32, y: f32, w: f32, h: f32, font_size: f32, text_color: u32,
}
static TEXTBOX_INFO: OnceLock<Mutex<Option<TextBoxInfo>>> = OnceLock::new();
fn textbox_info() -> &'static Mutex<Option<TextBoxInfo>> {
    TEXTBOX_INFO.get_or_init(|| Mutex::new(None))
}

#[derive(Clone, Copy)]
struct AudioSink {
    sample_rate: u32,
    channels: u32,
    bits: u32,
}

fn arrays() -> &'static Mutex<HashMap<usize, Vec<u8>>> {
    ARRAYS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn direct_buffers() -> &'static Mutex<HashMap<usize, (usize, i64)>> {
    DIRECT_BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ref_counts() -> &'static Mutex<HashMap<usize, u32>> {
    REF_COUNTS.get_or_init(|| Mutex::new(HashMap::new()))
}

thread_local! {
    // Pile des frames JNI locales du thread (PushLocalFrame/PopLocalFrame).
    static LOCAL_FRAMES: std::cell::RefCell<Vec<Vec<usize>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Enregistre un nouveau handle local (refcount 1) dans la frame courante.
fn register_local_handle(h: usize) {
    if h == 0 { return; }
    ref_counts().lock().unwrap().insert(h, 1);
    LOCAL_FRAMES.with(|frames| {
        let mut f = frames.borrow_mut();
        if let Some(frame) = f.last_mut() {
            frame.push(h);
        }
    });
}

/// Incremente la reference d'un handle gere (NewGlobalRef/NewLocalRef).
fn add_ref_handle(h: usize) -> usize {
    if h != 0 {
        let mut g = ref_counts().lock().unwrap();
        if let Some(c) = g.get_mut(&h) {
            *c = c.saturating_add(1);
        }
    }
    h
}

/// Libere une reference locale ou globale ; les donnees sous-jacentes sont
/// supprimees quand plus aucune reference ne pointe dessus.
fn release_handle(h: usize) {
    if h == 0 { return; }
    let remove = {
        let mut g = ref_counts().lock().unwrap();
        match g.get_mut(&h) {
            Some(c) if *c > 1 => {
                *c -= 1;
                false
            }
            Some(_) => {
                g.remove(&h);
                true
            }
            None => false, // handle pinned ou inconnu
        }
    };
    if remove {
        strings().lock().unwrap().remove(&h);
        object_classes().lock().unwrap().remove(&h);
        arrays().lock().unwrap().remove(&h);
        direct_buffers().lock().unwrap().remove(&h);
    }
}

/// Cree un handle local gere (string/objet/tableau) avec la classe donnee.
fn new_local_object(class: &str) -> usize {
    let h = next_handle();
    object_classes().lock().unwrap().insert(h, class.to_string());
    register_local_handle(h);
    h
}

unsafe extern "C" fn jni_new_direct_byte_buffer(
    _e: *mut c_void,
    addr: *mut c_void,
    cap: i64,
) -> *mut c_void {
    let h = new_local_object("java/nio/ByteBuffer");
    direct_buffers().lock().unwrap().insert(h, (addr as usize, cap));
    log(&format!(
        "NewDirectByteBuffer({addr:p}, {cap}) -> {h:#x}"
    ));
    h as *mut c_void
}
unsafe extern "C" fn jni_get_direct_buffer_address(_e: *mut c_void, buf: *mut c_void) -> *mut c_void {
    let b = direct_buffers().lock().unwrap().get(&(buf as usize)).copied();
    match b {
        Some((addr, _)) => addr as *mut c_void,
        None => std::ptr::null_mut(),
    }
}
unsafe extern "C" fn jni_get_direct_buffer_capacity(_e: *mut c_void, buf: *mut c_void) -> i64 {
    direct_buffers().lock().unwrap().get(&(buf as usize)).map(|v| v.1).unwrap_or(-1)
}
unsafe extern "C" fn jni_new_weak_global_ref(_e: *mut c_void, obj: *mut c_void) -> *mut c_void {
    obj
}
unsafe extern "C" fn jni_delete_weak_global_ref(_e: *mut c_void, _obj: *mut c_void) {}
unsafe extern "C" fn jni_get_object_ref_type(_e: *mut c_void, obj: *mut c_void) -> i32 {
    if obj.is_null() { 0 } else { 2 }
}
unsafe extern "C" fn jni_get_string_utf_region(
    _e: *mut c_void,
    _s: *mut c_void,
    _start: i32,
    _len: i32,
    _buf: *mut c_char,
) {
}
unsafe extern "C" fn jni_get_string_region(
    _e: *mut c_void,
    s: *mut c_void,
    start: i32,
    len: i32,
    buf: *mut u16,
) {
    let strings = strings();
    if let Some(text) = strings.lock().unwrap().get(&(s as usize)) {
        let utf16: Vec<u16> = text.iter().map(|&b| b as u16).collect();
        let start = start.max(0) as usize;
        if start < utf16.len() && !buf.is_null() {
            let n = (len.max(0) as usize).min(utf16.len() - start);
            std::ptr::copy_nonoverlapping(utf16[start..].as_ptr(), buf, n);
        }
    }
}

fn leave_restart_slot() -> &'static Mutex<Option<std::time::Instant>> {
    static SLOT: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn natives() -> &'static Mutex<HashMap<String, usize>> {
    NATIVES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Adresse d'une methode native enregistree via RegisterNatives.
pub fn native_ptr(name: &str) -> Option<usize> {
    natives().lock().unwrap().get(name).copied()
}

fn classes() -> &'static Mutex<HashMap<usize, String>> {
    CLASSES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn methods() -> &'static Mutex<HashMap<usize, MethodInfo>> {
    METHODS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn strings() -> &'static Mutex<HashMap<usize, Vec<u8>>> {
    STRINGS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn object_classes() -> &'static Mutex<HashMap<usize, String>> {
    OBJECT_CLASSES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn fields() -> &'static Mutex<HashMap<usize, FieldInfo>> {
    FIELDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn class_name_of(handle: usize) -> String {
    if let Some(n) = classes().lock().unwrap().get(&handle) {
        return n.clone();
    }
    if let Some(n) = object_classes().lock().unwrap().get(&handle) {
        return n.clone();
    }
    String::new()
}

fn new_string_handle(text: &str) -> usize {
    let h = next_handle();
    let mut b = text.as_bytes().to_vec();
    b.push(0);
    strings().lock().unwrap().insert(h, b);
    register_local_handle(h);
    h
}

/// Chaine "pinned" : creee par r4l et passee au moteur, jamais liberee par
/// DeleteLocalRef (le moteur n'en est pas proprietaire).
fn new_pinned_string(text: &str) -> usize {
    let h = next_handle();
    let mut b = text.as_bytes().to_vec();
    b.push(0);
    strings().lock().unwrap().insert(h, b);
    h
}

fn return_type_of(sig: &str) -> &str {
    match sig.rfind(')') {
        Some(i) => &sig[i + 1..],
        None => "V",
    }
}


#[derive(Clone, Copy, PartialEq)]
enum CallMode {
    Direct,
    A,
    V,
}

fn sig_arg_types(sig: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let b = sig.as_bytes();
    let mut i = 1usize; // skip '('
    while i < b.len() && b[i] != b')' {
        let c = b[i];
        match c {
            b'L' => {
                while i < b.len() && b[i] != b';' { i += 1; }
                out.push(b'L');
            }
            b'[' => {
                while i < b.len() && b[i] == b'[' { i += 1; }
                // skip element type
                if i < b.len() && b[i] == b'L' {
                    while i < b.len() && b[i] != b';' { i += 1; }
                }
                out.push(b'L');
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

/// Decode les arguments d'un appel JNI (direct, tableau jvalue* ou va_list).
fn decode_args(sig: &str, mode: CallMode, raw: &[usize]) -> Vec<u64> {
    let types = sig_arg_types(sig);
    let mut out = Vec::with_capacity(types.len());
    match mode {
        CallMode::Direct => {
            for i in 0..types.len() {
                out.push(raw.get(i).copied().unwrap_or(0) as u64);
            }
        }
        CallMode::A => {
            let ptr = raw.first().copied().unwrap_or(0) as *const u64;
            for i in 0..types.len() {
                let v = if ptr.is_null() { 0 } else { unsafe { *ptr.add(i) } };
                out.push(v);
            }
        }
        CallMode::V => {
            // va_list System V x86_64 : gp_offset, fp_offset, overflow, reg_save_area
            #[repr(C)]
            struct VaList {
                gp_offset: u32,
                fp_offset: u32,
                overflow: *const u8,
                reg_save: *const u8,
            }
            let vl = raw.first().copied().unwrap_or(0) as *const VaList;
            if vl.is_null() {
                return vec![0; types.len()];
            }
            let (mut gp, mut fp, overflow, reg_save) = unsafe {
                ((*vl).gp_offset, (*vl).fp_offset, (*vl).overflow, (*vl).reg_save)
            };
            let mut ov = overflow;
            for t in &types {
                let is_fp = matches!(*t, b'F' | b'D');
                let v: u64;
                if is_fp {
                    if fp < 176 && !reg_save.is_null() {
                        let p = unsafe { reg_save.add(fp as usize) };
                        v = if *t == b'F' {
                            unsafe { (*(p as *const f32)) as u64 }
                        } else {
                            unsafe { *(p as *const u64) }
                        };
                        fp += 16;
                    } else if *t == b'F' {
                        v = unsafe { (*(ov as *const f32)) as u64 };
                        ov = unsafe { ov.add(8) };
                    } else {
                        v = unsafe { *(ov as *const u64) };
                        ov = unsafe { ov.add(8) };
                    }
                } else {
                    if gp < 48 && !reg_save.is_null() {
                        v = unsafe { *(reg_save.add(gp as usize) as *const u64) };
                        gp += 8;
                    } else {
                        v = unsafe { *(ov as *const u64) };
                        ov = unsafe { ov.add(8) };
                    }
                }
                out.push(v);
            }
        }
    }
    out
}

fn dispatch_call(mid: usize, target: usize, raw_args: &[usize], mode: CallMode, is_static: bool) -> u64 {
    let info = methods().lock().unwrap().get(&mid).cloned();
    let (class, name, sig) = match info {
        Some(m) => (m.class, m.name, m.sig),
        None => {
            log(&format!("JNI call (unknown method={mid:#x}, args={raw_args:#x?})"));
            return 0;
        }
    };
    let args = decode_args(&sig, mode, raw_args);
    if raw_args[0] != 0 || raw_args[1] != 0 {
        log(&format!(
            "{}Call {}.{} sig={} args=({:#x?})",
            if is_static { "Static" } else { "Instance " },
            class.rsplit('/').next().unwrap_or(&class),
            name,
            sig,
            &args[..args.len().min(4)]
        ));
    }
    // Saisie texte : la couche Java Android affiche le clavier (showKeyboard)
    // puis rappelle nativePassText a chaque modification du champ. On simule
    // ce pont : on memorise l'id du TextBox actif et on pousse le texte X11.
    if is_static && class.ends_with("NativeGLJavaInterface") {
        if name == "showKeyboard" {
            let id = args.first().copied().unwrap_or(0);
            let arr_h = args.get(2).copied().unwrap_or(0) as usize;
            let bytes = arrays().lock().unwrap().get(&arr_h).cloned().unwrap_or_default();
            let mut end = bytes.len();
            while end > 0 && bytes[end - 1] == 0 { end -= 1; }
            let initial = String::from_utf8_lossy(&bytes[..end]).to_string();
            let mut tb = textbox().lock().unwrap();
            *tb = (id, initial.clone());
            log(&format!("showKeyboard(id={id:#x}, initial text {} bytes, manual={})", end, args.get(1).copied().unwrap_or(0)));
            drop(tb);
            if let Some(ti) = *textbox_info().lock().unwrap() {
                unsafe { r4l_text_overlay_set_rect(ti.x, ti.y, ti.w, ti.h, ti.font_size, ti.text_color) };
            }
            text_overlay_set(&initial);
            return 0;
        }
        if name == "hideKeyboard" {
            log("hideKeyboard");
            {
                let mut tb = textbox().lock().unwrap();
                *tb = (0, String::new());
            }
            text_overlay_hide();
            return 0;
        }
    }
    // ExperienceSession$b.a() (callback Java de gameDidLeave) appelle
    // nativeOnFragmentStop() cote natif : sans cela le moteur garde le
    // fragment de jeu actif et l'entree de la LuaApp reste inactive apres
    // un retour au menu (impossible de relancer un jeu sans redemarrer).
    if is_static && class.ends_with("NativeGLJavaInterface") && name == "gameDidLeave" {
        if let Some(addr) = native_ptr("nativeOnFragmentStop") {
            let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
            log("gameDidLeave -> nativeOnFragmentStop()");
            f(env_ptr(), target);
            log("gameDidLeave -> nativeOnFragmentStop() finished");
        } else {
            log("gameDidLeave -> nativeOnFragmentStop missing");
        }
        // Cote Java, quitter un jeu termine l'ExperienceSession et ramene
        // l'activite au menu : la LuaApp est reinitialisee (stage
        // InitializedLuaApp). Le moteur seul ne fait que replaceDataModel ->
        // stage LuaApp, ce qui laisse l'UI navigable mais empeche de relancer
        // une experience. On rejoue donc l'initialisation LuaApp differee.
        if std::env::var("R4L_LEAVE_FIX").map(|v| v != "0").unwrap_or(true) {
            let delay_ms: u64 = std::env::var("R4L_LEAVE_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(900);
            *leave_restart_slot().lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_millis(delay_ms));
            log(&format!("gameDidLeave -> LuaApp reinit scheduled in {delay_ms} ms"));
        }
        return 0;
    }
    // Valeurs simulees pour les callbacks Java les plus visibles.
    match name.as_str() {
        // String.getBytes(charset) : utilise par le natif pour convertir le texte
        // recu de syncTextboxTextAndCursorPosition2 / nativePassText.
        "getBytes" if !is_static => {
            let this_h = target;
            let mut text = strings().lock().unwrap().get(&this_h).cloned().unwrap_or_default();
            if text.last() == Some(&0) { text.pop(); }
            let arr = new_local_object("[B");
            arrays().lock().unwrap().insert(arr, text);
            return arr as u64;
        }
        "getLocale" | "getRobloxLocale" | "getGameLocale" => {
            return new_string_handle("en_US") as u64
        }
        "getUsername" | "getDisplayName" | "getAlternateName" => {
            return new_string_handle("Guest") as u64
        }
        "getPlatformName" => return new_string_handle("Android") as u64,
        "getTheme" => return new_string_handle("Dark") as u64,
        "getFilesDir" => return new_string_handle("/data/user/0/com.roblox.client/files") as u64,
        "getAppVersion" => return new_string_handle("2.745.1142") as u64,
        "getProcessTimestamp" => return 1,
        "getLastLoggedInUser" | "getLastLoggedInUserId" => return new_string_handle("") as u64,
        "getPublicIPv4Addresseses" => return new_string_handle("") as u64,
        // Audio Java (FMOD) : org.fmod.FMOD / org.fmod.AudioDevice.
        "checkInit" => return 1,
        "supportsLowLatency" | "supportsAAudio" => return 0,
        "init" if class.ends_with("org/fmod/AudioDevice") => {
            // AudioDevice.init(channels, sampleRate, bufferSize, format)
            // (le Java d'origine construit un AudioTrack PCM 16 bits).
            let channels = (args.first().copied().unwrap_or(2) as u32 & 0xffff).max(1);
            let sample_rate = (args.get(1).copied().unwrap_or(48000) as u32) & 0xffffffff;
            let bits = 16u32;
            log(&format!("AudioDevice.init sample_rate={sample_rate} channels={channels} bits={bits}"));
            let sink = AudioSink { sample_rate, channels, bits };
            *AUDIO.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(sink);
            return 1;
        }
        "write" if class.ends_with("org/fmod/AudioDevice") => {
            let arr = args.first().copied().unwrap_or(0) as usize;
            let size = args.get(1).copied().unwrap_or(0) as usize;
            let g = arrays().lock().unwrap();
            if let Some(buf) = g.get(&arr) {
                let n = size.min(buf.len());
                audio_write(&buf[..n]);
            }
            return 0;
        }
        "close" if class.ends_with("org/fmod/AudioDevice") => {
            audio_close();
            return 0;
        }
        // Parametres auto-value / modeles utilises par nativeAppBridgeV2*
        "baseURL" => return new_string_handle("https://www.roblox.com") as u64,
        "userAgent" => return new_string_handle("Mozilla/5.0 (16630MB; 1080x2340; 1080x2340; 412x892; Pixel_6; 10) AppleWebKit/537.36 (KHTML, like Gecko)  Roblox/WinInet 2.745.1142 Tablet Hybrid() GooglePlayStore RobloxApp/2.745.1142 (GlobalDist; GooglePlayStore)") as u64,
        "buildVariant" => return new_string_handle("release") as u64,
        "deviceParams" => {
            return new_local_object("com/roblox/engine/jni/model/DeviceParams") as u64
        }
        "platformParams" => {
            return new_local_object("com/roblox/engine/jni/model/PlatformParams") as u64
        }
        "selectedTheme" => return new_string_handle("Dark") as u64,
        "username" => return new_string_handle("Guest") as u64,
        "surface" => return new_local_object("android/view/Surface") as u64,
        "vrContext" => return 0,
        "isTablet" => return 1,
        "isPotato" | "isVrDevice" | "isUnder13" => return 0,
        "pioneerPlaceId" | "appUserId" | "membershipType"
        | "conversationId" | "referredByPlayerId" => return 0,
        "userId" => {
            return if class.contains("StartGameParams") {
                std::env::var("R4L_USER_ID").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
            } else {
                0
            }
        }
        "joinRequestType" if class.contains("StartGameParams") => {
            return std::env::var("R4L_JOIN_REQUEST_TYPE").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0i64) as u64
        }
        "placeId" => {
            return if class.contains("StartGameParams") {
                std::env::var("R4L_PLACE_ID").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(1818) as u64
            } else {
                0
            }
        }
        "gameId" if class.contains("StartGameParams") => {
            let gid = std::env::var("R4L_GAME_ID").unwrap_or_default();
            return new_string_handle(&gid) as u64
        }
        "joinAttemptId" if class.contains("StartGameParams") => {
            // UUID v4-like stable par processus (pas de crate externe).
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            let a = (t.as_nanos() as u64) ^ ((std::process::id() as u64) << 32);
            let b = a.rotate_left(29) ^ 0x9e3779b97f4a7c15;
            let s = format!("{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
                (a >> 32) as u32, (a >> 16) as u16, (a & 0xfff) as u16,
                ((b >> 52) as u16) & 0xfff, b & 0xffffffffffff);
            return new_string_handle(&s) as u64
        }
        "joinAttemptOrigin" if class.contains("StartGameParams") => {
            let o = std::env::var("R4L_JOIN_ORIGIN").unwrap_or_else(|_| "StartGame".into());
            return new_string_handle(&o) as u64
        }
        "launchData" if class.contains("StartGameParams") => {
            let v = std::env::var("R4L_LAUNCH_DATA").unwrap_or_default();
            return new_string_handle(&v) as u64
        }
        "appStarterPlace" | "appStarterScript" | "gameIdToExclude"
        | "accessCode" | "callId" | "eventId" | "gameJoinContext" | "isoContext"
        | "launchData"
        | "linkCode" | "referralPage" | "reservedServerAccessCode" => {
            return new_string_handle("") as u64
        }
        _ => {}
    }
    let ret = return_type_of(&sig).as_bytes();
    match ret.first().copied() {
        Some(b'V') => 0,
        Some(b'Z') | Some(b'B') | Some(b'C') | Some(b'S') | Some(b'I') | Some(b'J') => 0,
        Some(b'F') | Some(b'D') => 0,
        Some(b'L') => {
            let cname = sig
                .rsplit(')')
                .next()
                .and_then(|r| r.strip_prefix('L'))
                .and_then(|r| r.split(';').next())
                .unwrap_or("");
            new_local_object(cname) as u64
        }
        Some(b'[') => {
            new_local_object(return_type_of(&sig)) as u64
        }
        _ => 0,
    }
}

macro_rules! call_fn {
    ($fname:ident, $ret:ty, $is_static:expr, $mode:expr) => {
        unsafe extern "C" fn $fname(
            _e: *mut c_void,
            target: *mut c_void,
            mid: *mut c_void,
            a1: usize,
            a2: usize,
            a3: usize,
            a4: usize,
            a5: usize,
            a6: usize,
            a7: usize,
            a8: usize,
        ) -> $ret {
            let this = if $is_static { 0 } else { target as usize };
            dispatch_call(mid as usize, this, &[a1, a2, a3, a4, a5, a6, a7, a8], $mode, $is_static) as $ret
        }
    };
}
call_fn!(jni_call_static_ret, u64, true, CallMode::Direct);
call_fn!(jni_call_static_a_ret, u64, true, CallMode::A);
call_fn!(jni_call_static_v_ret, u64, true, CallMode::V);
call_fn!(jni_call_static_f32, f32, true, CallMode::Direct);
call_fn!(jni_call_static_a_f32, f32, true, CallMode::A);
call_fn!(jni_call_static_v_f32, f32, true, CallMode::V);
call_fn!(jni_call_static_f64, f64, true, CallMode::Direct);
call_fn!(jni_call_static_a_f64, f64, true, CallMode::A);
call_fn!(jni_call_static_v_f64, f64, true, CallMode::V);
call_fn!(jni_call_instance_ret, u64, false, CallMode::Direct);
call_fn!(jni_call_instance_a_ret, u64, false, CallMode::A);
call_fn!(jni_call_instance_v_ret, u64, false, CallMode::V);
call_fn!(jni_call_instance_f32, f32, false, CallMode::Direct);
call_fn!(jni_call_instance_a_f32, f32, false, CallMode::A);
call_fn!(jni_call_instance_v_f32, f32, false, CallMode::V);
call_fn!(jni_call_instance_f64, f64, false, CallMode::Direct);
call_fn!(jni_call_instance_a_f64, f64, false, CallMode::A);
call_fn!(jni_call_instance_v_f64, f64, false, CallMode::V);

unsafe extern "C" fn jni_get_object_field(_e: *mut c_void, _obj: *mut c_void, fid: *mut c_void) -> *mut c_void {
    let info = fields().lock().unwrap().get(&(fid as usize)).cloned();
    let name = info.as_ref().map(|f| f.name.as_str()).unwrap_or("");
    let dynamic_asset = format!("{}/assets/assets/content/", engine_root());
    let val: &str = match name {
        "osVersion" => "13",
        "RELEASE" => "13",
        "MODEL" | "DEVICE" => "Pixel 6",
        "MANUFACTURER" | "BRAND" => "Google",
        "PRODUCT" => "sdk_gphone64_x86_64",
        "HARDWARE" => "ranchu",
        "FINGERPRINT" => "google/sdk_gphone64_x86_64/emu64xa:13/TQ2A.230505.002/1:user/release-keys",
        "deviceName" => "Roblox4Linux",
        "appVersion" => "2.745.1142",
        "manufacturer" => "Roblox4Linux",
        "deviceSku" => "r4l",
        "appBuildVariant" => "release",
        "socModel" => "r4l",
        "displayResolution" => "1280x720",
        "country" => "US",
        "networkType" => "wifi",
        "assetFolderPath" => dynamic_asset.as_str(),
        "testDeviceName" => "",
        _ => "",
    };
    if !name.is_empty() {
        log(&format!("GetObjectField({name}) -> \"{val}\""));
    }
    new_string_handle(val) as *mut c_void
}
unsafe extern "C" fn jni_get_bool_field(_e: *mut c_void, _obj: *mut c_void, fid: *mut c_void) -> u8 {
    let info = fields().lock().unwrap().get(&(fid as usize)).cloned();
    let name = info.as_ref().map(|f| f.name.as_str()).unwrap_or("");
    let v = match name {
        "cpu64Bit" | "isMouseDevice" | "isKeyboardDevice" => 1,
        "isTouchDevice" => 0,
        _ => 0,
    };
    if !name.is_empty() {
        log(&format!("GetBoolField({name}) -> {v}"));
    }
    v
}
unsafe extern "C" fn jni_get_zero_field(_e: *mut c_void, _obj: *mut c_void, _fid: *mut c_void) -> u64 { 0 }
unsafe extern "C" fn jni_get_prim_field(_e: *mut c_void, _obj: *mut c_void, fid: *mut c_void) -> u64 {
    let info = fields().lock().unwrap().get(&(fid as usize)).cloned();
    let name = info.as_ref().map(|f| f.name.as_str()).unwrap_or("");
    let sig = info.as_ref().map(|f| f.sig.as_str()).unwrap_or("");
    let v: u64 = match name {
        "SDK_INT" => 33,
        "deviceTotalMemoryMB" => 4096,
        "displayPhysicalWidthPixels" => 1280,
        "displayPhysicalHeightPixels" => 720,
        "memoryClass" => 256,
        "largeMemoryClass" => 512,
        "isLowRamDevice" => 0,
        "isChrome" => 0,
        "viewportWidthMm" => 160,
        "viewportHeightMm" => 90,
        "isKeyboardDevice" | "isMouseDevice" => 1,
        "isTouchDevice" => 0,
        "cpu64Bit" => 1,
        "lowMemoryKillerBackgroundAppThreshold" => 0,
        "lowMemoryKillerForegroundAppThreshold" => 0,
        _ => match sig.as_bytes().first() {
            Some(b'Z') | Some(b'B') | Some(b'C') | Some(b'S') | Some(b'I') | Some(b'J') => 0,
            _ => 0,
        },
    };
    if !name.is_empty() {
        log(&format!("GetPrimField({name}, {sig}) -> {v}"));
    }
    v
}
unsafe extern "C" fn jni_get_object_field_f32(_e: *mut c_void, _obj: *mut c_void, fid: *mut c_void) -> f32 {
    let info = fields().lock().unwrap().get(&(fid as usize)).cloned();
    let name = info.as_ref().map(|f| f.name.as_str()).unwrap_or("");
    match name {
        "dpiScale" => 1.0,
        _ => 0.0,
    }
}
unsafe extern "C" fn jni_get_object_field_f64(_e: *mut c_void, _obj: *mut c_void, _fid: *mut c_void) -> f64 { 0.0 }
unsafe extern "C" fn jni_set_field_noop() {}
unsafe extern "C" fn jni_get_static_object_field(_e: *mut c_void, _c: *mut c_void, fid: *mut c_void) -> *mut c_void {
    jni_get_object_field(std::ptr::null_mut(), std::ptr::null_mut(), fid)
}

unsafe extern "C" fn jni_new_object(
    _e: *mut c_void,
    clazz: *mut c_void,
    mid: *mut c_void,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
    a8: usize,
) -> *mut c_void {
    let _ = (a1, a2, a3, a4, a5, a6, a7, a8);
    let info = methods().lock().unwrap().get(&(mid as usize)).cloned();
    let cname = info.as_ref().map(|m| m.class.clone()).unwrap_or_else(|| class_name_of(clazz as usize));
    let h = new_local_object(&cname);
    log(&format!("NewObject(clazz={clazz:p}, mid={mid:p}) -> {h:#x}"));
    h as *mut c_void
}

unsafe extern "C" fn jni_new_object_v(
    e: *mut c_void, clazz: *mut c_void, mid: *mut c_void, args: *mut c_void,
) -> *mut c_void {
    let info = methods().lock().unwrap().get(&(mid as usize)).cloned();
    if let Some(m) = info.as_ref() {
        if m.class.ends_with("NativeTextBoxInfo") && !args.is_null() {
            #[repr(C)]
            struct VaTag { gp: u32, fp: u32, ov: *mut u8, reg: *mut u8 }
            let v = &mut *(args as *mut VaTag);
            let mut gp = v.gp; let mut fp = v.fp; let mut ov = v.ov; let reg = v.reg;
            let next_gp = |gp: &mut u32, ov: &mut *mut u8| -> u64 {
                if *gp <= 40 {
                    let x = *(reg.add(*gp as usize) as *const u64); *gp += 8; x
                } else {
                    let p = (*ov as *mut u64).read_unaligned(); *ov = ov.add(8); p
                }
            };
            let next_fp = |fp: &mut u32, ov: &mut *mut u8| -> f64 {
                if *fp <= 160 {
                    let x = *(reg.add(*fp as usize) as *const f64); *fp += 16; x
                } else {
                    let p = (*ov as *mut f64).read_unaligned(); *ov = ov.add(8); p
                }
            };
            let x = next_fp(&mut fp, &mut ov) as f32;
            let y = next_fp(&mut fp, &mut ov) as f32;
            let w = next_fp(&mut fp, &mut ov) as f32;
            let h = next_fp(&mut fp, &mut ov) as f32;
            let font_size = next_fp(&mut fp, &mut ov) as f32;
            let multiline = next_gp(&mut gp, &mut ov) != 0;
            let xalign = next_gp(&mut gp, &mut ov) as i32;
            let yalign = next_gp(&mut gp, &mut ov) as i32;
            let text_color = next_gp(&mut gp, &mut ov) as u32;
            let _font = next_gp(&mut gp, &mut ov) as i32;
            let _ti = next_gp(&mut gp, &mut ov) as i32;
            let _rk = next_gp(&mut gp, &mut ov) as i32;
            let _manual = next_gp(&mut gp, &mut ov);
            let _wrapped = next_gp(&mut gp, &mut ov);
            let _editable = next_gp(&mut gp, &mut ov);
            let p0 = next_fp(&mut fp, &mut ov) as f32;
            let p1 = next_fp(&mut fp, &mut ov) as f32;
            let p2 = next_fp(&mut fp, &mut ov) as f32;
            let p3 = next_fp(&mut fp, &mut ov) as f32;
            let ti = TextBoxInfo { x, y, w, h, font_size, text_color };
            if std::env::var_os("R4L_TEXT_DEBUG").is_some() {
                log(&format!("NativeTextBoxInfo(x={x:.1}, y={y:.1}, w={w:.1}, h={h:.1}, font={font_size:.1}, color={text_color:#x}, xAlign={xalign}, yAlign={yalign}, ml={multiline}, pad=({p0:.1},{p1:.1},{p2:.1},{p3:.1}))"));
            }
            // Le moteur construit parfois un NativeTextBoxInfo vide (x=y=w=h=0)
            // apres l'objet reel : ne pas ecraser la geometrie valide.
            if ti.w >= 8.0 && ti.h >= 8.0 {
                *textbox_info().lock().unwrap() = Some(ti);
            }
        }
    }
    jni_new_object(e, clazz, mid, 0, 0, 0, 0, 0, 0, 0, 0)
}
unsafe extern "C" fn jni_new_object_a(
    e: *mut c_void, clazz: *mut c_void, mid: *mut c_void, args: *mut c_void,
) -> *mut c_void {
    let info = methods().lock().unwrap().get(&(mid as usize)).cloned();
    if let Some(m) = info.as_ref() {
        if m.class.ends_with("NativeTextBoxInfo") && !args.is_null() {
            let p = args as *const u64;
            let f = |i: usize| f32::from_bits(*(p.add(i) as *const u32));
            let iv = |i: usize| *(p.add(i) as *const i32);
            let bv = |i: usize| (*(p.add(i) as *const u8)) != 0;
            let ti = TextBoxInfo {
                x: f(0), y: f(1), w: f(2), h: f(3), font_size: f(4),
                text_color: iv(9) as u32,
            };
            log(&format!("NativeTextBoxInfo(x={:.1}, y={:.1}, w={:.1}, h={:.1}, font={:.1}, color={:#x}, xAlign={}, yAlign={}, ml={}, editable={})",
                ti.x, ti.y, ti.w, ti.h, ti.font_size, ti.text_color, iv(6), iv(7), bv(5), bv(14)));
            *textbox_info().lock().unwrap() = Some(ti);
        }
    }
    jni_new_object(e, clazz, mid, 0, 0, 0, 0, 0, 0, 0, 0)
}

fn log(msg: &str) {
    static LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let limit = *LIMIT.get_or_init(|| {
        std::env::var("R4L_LOG_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(1200)
    });
    let n = LOG_COUNT.fetch_add(1, Ordering::Relaxed);
    if n < limit {
        eprintln!("[r4l:jni] {msg}");
    } else if n == 1200 {
        eprintln!("[r4l:jni] (log limit reached)");
    }
}

fn next_handle() -> usize {
    HANDLE_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Cree un handle d'objet simule "pinned" (propriete de r4l, non libere par
/// les DeleteLocalRef du moteur).
pub fn make_object(class: &str) -> usize {
    let h = next_handle();
    object_classes().lock().unwrap().insert(h, class.to_string());
    h
}

/// Retourne un handle de classe unique et immortel pour un nom donne.
fn intern_class(class: &str) -> usize {
    let mut cache = CLASS_HANDLES.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if let Some(&h) = cache.get(class) {
        return h;
    }
    let h = next_handle();
    classes().lock().unwrap().insert(h, class.to_string());
    cache.insert(class.to_string(), h);
    h
}

/// Cree (ou reutilise) un handle de classe Java simulee.
pub fn make_class(class: &str) -> usize {
    intern_class(class)
}

fn intern_method_id(class: &str, name: &str, sig: &str, log_kind: &str, class_handle: usize) -> usize {
    let key = (class.to_string(), name.to_string(), sig.to_string());
    let mut ids = METHOD_IDS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if let Some(&h) = ids.get(&key) {
        log(&format!(
            "{}MethodID(clazz={class_handle:#x} [{class}], \"{name}\", \"{sig}\") -> {h:#x}",
            if log_kind == "Static" { "GetStatic" } else { "Get" }
        ));
        return h;
    }
    let h = next_handle();
    methods().lock().unwrap().insert(h, MethodInfo {
        class: class.to_string(), name: name.to_string(), sig: sig.to_string(),
    });
    ids.insert(key, h);
    log(&format!(
        "{}MethodID(clazz={class_handle:#x} [{class}], \"{name}\", \"{sig}\") -> {h:#x}",
        if log_kind == "Static" { "GetStatic" } else { "Get" }
    ));
    h
}

fn intern_field_id(class: &str, name: &str, sig: &str, is_static: bool, class_handle: usize) -> usize {
    let key = (class.to_string(), name.to_string(), sig.to_string());
    let mut ids = FIELD_IDS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if let Some(&h) = ids.get(&key) {
        log(&format!(
            "{}FieldID(clazz={class_handle:#x} [{class}], \"{name}\", \"{sig}\") -> {h:#x}",
            if is_static { "GetStatic" } else { "Get" }
        ));
        return h;
    }
    let h = next_handle();
    fields().lock().unwrap().insert(h, FieldInfo {
        class: class.to_string(), name: name.to_string(), sig: sig.to_string(),
    });
    ids.insert(key, h);
    log(&format!(
        "{}FieldID(clazz={class_handle:#x} [{class}], \"{name}\", \"{sig}\") -> {h:#x}",
        if is_static { "GetStatic" } else { "Get" }
    ));
    h
}

fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        return "(null)";
    }
    unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("(non-utf8)")
}

fn env_ptr() -> *mut c_void {
    ENV_OBJ.with(|p| {
        let mut v = p.get();
        if v == 0 {
            let funcs = ENV_FUNCS.get_or_init(build_env_table);
            let obj: &'static Interface = Box::leak(Box::new(Interface {
                functions: funcs.as_ptr() as *const *const c_void,
            }));
            v = obj as *const Interface as usize;
            p.set(v);
        }
        v as *mut c_void
    })
}

fn vm_ptr() -> *mut c_void {
    let p = VM_OBJ.get_or_init(|| {
        let funcs = VM_FUNCS.get_or_init(build_vm_table);
        let obj: &'static Interface = Box::leak(Box::new(Interface {
            functions: funcs.as_ptr() as *const *const c_void,
        }));
        obj as *const Interface as usize
    });
    *p as *mut c_void
}

extern "C" {
    fn r4l_generic_stub_c() -> usize;
}
unsafe extern "C" fn generic_stub() -> usize {
    r4l_generic_stub_c()
}

/* ------------------------------- JNIEnv ---------------------------------- */

unsafe extern "C" fn jni_get_version(_e: *mut c_void) -> i32 {
    JNI_VERSION_1_6
}

unsafe extern "C" fn jni_find_class(_e: *mut c_void, name: *const c_char) -> *mut c_void {
    let n = cstr(name).to_string();
    let h = intern_class(&n);
    log(&format!("FindClass(\"{n}\") -> {h:#x}"));
    h as *mut c_void
}

unsafe extern "C" fn jni_get_method_id(
    _e: *mut c_void,
    class: *mut c_void,
    name: *const c_char,
    sig: *const c_char,
) -> *mut c_void {
    let cname = class_name_of(class as usize);
    let h = intern_method_id(&cname, cstr(name), cstr(sig), "Instance", class as usize);
    h as *mut c_void
}

unsafe extern "C" fn jni_get_static_method_id(
    _e: *mut c_void,
    class: *mut c_void,
    name: *const c_char,
    sig: *const c_char,
) -> *mut c_void {
    let cname = class_name_of(class as usize);
    let h = intern_method_id(&cname, cstr(name), cstr(sig), "Static", class as usize);
    h as *mut c_void
}

unsafe extern "C" fn jni_get_field_id(
    _e: *mut c_void,
    class: *mut c_void,
    name: *const c_char,
    sig: *const c_char,
) -> *mut c_void {
    let cname = class_name_of(class as usize);
    let h = intern_field_id(&cname, cstr(name), cstr(sig), false, class as usize);
    h as *mut c_void
}

unsafe extern "C" fn jni_get_static_field_id(
    _e: *mut c_void,
    class: *mut c_void,
    name: *const c_char,
    sig: *const c_char,
) -> *mut c_void {
    let cname = class_name_of(class as usize);
    let h = intern_field_id(&cname, cstr(name), cstr(sig), true, class as usize);
    h as *mut c_void
}

#[repr(C)]
struct NativeMethod {
    name: *const c_char,
    signature: *const c_char,
    fn_ptr: *mut c_void,
}

unsafe extern "C" fn jni_register_natives(
    _e: *mut c_void,
    class: *mut c_void,
    methods: *const NativeMethod,
    n: i32,
) -> i32 {
    log(&format!("RegisterNatives(clazz={class:p}, n={n})"));
    for i in 0..n.max(0) as usize {
        let m = &*methods.add(i);
        let nm = cstr(m.name).to_string();
        log(&format!(
            "  -> \"{}\" \"{}\" -> {:p}",
            nm,
            cstr(m.signature),
            m.fn_ptr
        ));
        natives().lock().unwrap().insert(nm, m.fn_ptr as usize);
    }
    JNI_OK
}

unsafe extern "C" fn jni_new_global_ref(_e: *mut c_void, obj: *mut c_void) -> *mut c_void {
    NEW_GLOBAL_COUNT.fetch_add(1, Ordering::Relaxed);
    add_ref_handle(obj as usize) as *mut c_void
}
unsafe extern "C" fn jni_delete_local_ref(_e: *mut c_void, obj: *mut c_void) {
    DELETE_LOCAL_COUNT.fetch_add(1, Ordering::Relaxed);
    release_handle(obj as usize);
}
unsafe extern "C" fn jni_delete_global_ref(_e: *mut c_void, obj: *mut c_void) {
    DELETE_GLOBAL_COUNT.fetch_add(1, Ordering::Relaxed);
    release_handle(obj as usize);
}
unsafe extern "C" fn jni_new_local_ref(_e: *mut c_void, obj: *mut c_void) -> *mut c_void {
    add_ref_handle(obj as usize) as *mut c_void
}
unsafe extern "C" fn jni_is_same_object(_e: *mut c_void, a: *mut c_void, b: *mut c_void) -> u8 {
    (a == b) as u8
}
unsafe extern "C" fn jni_ensure_local_capacity(_e: *mut c_void, cap: i32) -> i32 {
    let _ = cap;
    JNI_OK
}
unsafe extern "C" fn jni_push_local_frame(_e: *mut c_void, cap: i32) -> i32 {
    let _ = cap;
    LOCAL_FRAMES.with(|frames| frames.borrow_mut().push(Vec::new()));
    JNI_OK
}
unsafe extern "C" fn jni_pop_local_frame(_e: *mut c_void, res: *mut c_void) -> *mut c_void {
    POP_FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
    let r = res as usize;
    let frame = LOCAL_FRAMES.with(|frames| frames.borrow_mut().pop());
    if let Some(list) = frame {
        let mut kept = false;
        for h in list {
            if !kept && r != 0 && h == r {
                kept = true;
                // Le resultat est promu dans la frame parente.
                LOCAL_FRAMES.with(|frames| {
                    let mut f = frames.borrow_mut();
                    if let Some(parent) = f.last_mut() {
                        parent.push(h);
                    }
                });
                continue;
            }
            release_handle(h);
        }
    }
    res
}
unsafe extern "C" fn jni_get_object_class(_e: *mut c_void, obj: *mut c_void) -> *mut c_void {
    let c = object_classes().lock().unwrap().get(&(obj as usize)).cloned()
        .unwrap_or_else(|| "Ljava/lang/Object;".to_string());
    intern_class(&c) as *mut c_void
}
unsafe extern "C" fn jni_is_instance_of(
    _e: *mut c_void,
    _obj: *mut c_void,
    _clazz: *mut c_void,
) -> u8 {
    0
}
unsafe extern "C" fn jni_exception_occurred(_e: *mut c_void) -> *mut c_void {
    std::ptr::null_mut()
}
unsafe extern "C" fn jni_exception_describe(_e: *mut c_void) {}
unsafe extern "C" fn jni_exception_clear(_e: *mut c_void) {}
unsafe extern "C" fn jni_exception_check(_e: *mut c_void) -> u8 {
    0
}
unsafe extern "C" fn jni_throw(_e: *mut c_void, obj: *mut c_void) -> i32 {
    log(&format!("Throw({obj:p})"));
    0
}
unsafe extern "C" fn jni_throw_new(
    _e: *mut c_void,
    clazz: *mut c_void,
    msg: *const c_char,
) -> i32 {
    log(&format!("ThrowNew(clazz={clazz:p}, \"{}\")", cstr(msg)));
    0
}
unsafe extern "C" fn jni_fatal_error(_e: *mut c_void, msg: *const c_char) -> ! {
    eprintln!("[r4l:jni] FatalError: {}", cstr(msg));
    std::process::abort()
}
unsafe extern "C" fn jni_new_string_utf(_e: *mut c_void, s: *const c_char) -> *mut c_void {
    let text = cstr(s).to_string();
    let h = new_string_handle(&text);
    if !COOKIE_LOG_SENSITIVE.load(Ordering::Relaxed) {
        log(&format!("NewStringUTF(\"{text}\") -> {h:#x}"));
    }
    h as *mut c_void
}
unsafe extern "C" fn jni_get_string_utf_chars(
    _e: *mut c_void,
    s: *mut c_void,
    is_copy: *mut u8,
) -> *const c_char {
    if !is_copy.is_null() { *is_copy = 0; }
    let g = strings().lock().unwrap();
    if let Some(v) = g.get(&(s as usize)) {
        return v.as_ptr() as *const c_char;
    }
    static EMPTY: &[u8] = b"\0";
    EMPTY.as_ptr() as *const c_char
}
unsafe extern "C" fn jni_release_string_utf_chars(
    _e: *mut c_void,
    _s: *mut c_void,
    _chars: *const c_char,
) {
}
unsafe extern "C" fn jni_get_string_utf_length(_e: *mut c_void, s: *mut c_void) -> i32 {
    let g = strings().lock().unwrap();
    match g.get(&(s as usize)) {
        Some(v) => v.len().saturating_sub(1) as i32,
        None => 0,
    }
}
unsafe extern "C" fn jni_get_string_length(_e: *mut c_void, s: *mut c_void) -> i32 {
    let g = strings().lock().unwrap();
    match g.get(&(s as usize)) {
        Some(v) => String::from_utf8_lossy(&v[..v.len().saturating_sub(1)]).chars().count() as i32,
        None => 0,
    }
}
unsafe extern "C" fn jni_get_array_length(_e: *mut c_void, a: *mut c_void) -> i32 {
    if let Some(v) = arrays().lock().unwrap().get(&(a as usize)) {
        return v.len() as i32;
    }
    0
}
unsafe extern "C" fn jni_new_byte_array(_e: *mut c_void, len: i32) -> *mut c_void {
    let h = new_local_object("[B");
    arrays().lock().unwrap().insert(h, vec![0u8; len.max(0) as usize]);
    h as *mut c_void
}
unsafe extern "C" fn jni_set_byte_array_region(
    _e: *mut c_void,
    arr: *mut c_void,
    start: i32,
    len: i32,
    buf: *const c_char,
) {
    if buf.is_null() || start < 0 || len <= 0 {
        return;
    }
    let mut g = arrays().lock().unwrap();
    if let Some(v) = g.get_mut(&(arr as usize)) {
        let s = start as usize;
        let n = (len as usize).min(v.len().saturating_sub(s));
        if n > 0 {
            std::ptr::copy_nonoverlapping(buf as *const u8, v.as_mut_ptr().add(s), n);
        }
    }
}
unsafe extern "C" fn jni_get_byte_array_region(
    _e: *mut c_void,
    arr: *mut c_void,
    start: i32,
    len: i32,
    buf: *mut c_char,
) {
    if buf.is_null() || start < 0 || len <= 0 {
        return;
    }
    let g = arrays().lock().unwrap();
    if let Some(v) = g.get(&(arr as usize)) {
        let s = start as usize;
        let n = (len as usize).min(v.len().saturating_sub(s));
        if n > 0 {
            std::ptr::copy_nonoverlapping(v.as_ptr().add(s), buf as *mut u8, n);
        }
    }
}
unsafe extern "C" fn jni_get_byte_array_elements(
    _e: *mut c_void,
    arr: *mut c_void,
    is_copy: *mut u8,
) -> *mut c_char {
    if !is_copy.is_null() { *is_copy = 0; }
    let mut g = arrays().lock().unwrap();
    match g.get_mut(&(arr as usize)) {
        Some(v) => v.as_mut_ptr() as *mut c_char,
        None => std::ptr::null_mut(),
    }
}
unsafe extern "C" fn jni_release_byte_array_elements(
    _e: *mut c_void,
    _arr: *mut c_void,
    _elems: *mut c_char,
    _mode: i32,
) {
}
unsafe extern "C" fn jni_get_primitive_array_critical(_e: *mut c_void, arr: *mut c_void, _mode: i32) -> *mut c_void {
    let mut g = arrays().lock().unwrap();
    match g.get_mut(&(arr as usize)) {
        Some(v) => v.as_mut_ptr() as *mut c_void,
        None => std::ptr::null_mut(),
    }
}
unsafe extern "C" fn jni_release_primitive_array_critical(_e: *mut c_void, _arr: *mut c_void, _car: *mut c_void, _mode: i32) {}
unsafe extern "C" fn jni_get_java_vm(_e: *mut c_void, pvm: *mut *mut c_void) -> i32 {
    if !pvm.is_null() {
        *pvm = vm_ptr();
    }
    JNI_OK
}
unsafe extern "C" fn jni_monitor_enter(_e: *mut c_void, _obj: *mut c_void) -> i32 {
    JNI_OK
}
unsafe extern "C" fn jni_monitor_exit(_e: *mut c_void, _obj: *mut c_void) -> i32 {
    JNI_OK
}

fn build_env_table() -> Vec<usize> {
    let mut t = vec![generic_stub as *const () as usize; ENV_TABLE_LEN];
    let mut set = |i: usize, f: usize| t[i] = f;
    set(4, jni_get_version as *const () as usize);
    set(6, jni_find_class as *const () as usize);
    set(13, jni_throw as *const () as usize);
    set(14, jni_throw_new as *const () as usize);
    set(15, jni_exception_occurred as *const () as usize);
    set(16, jni_exception_describe as *const () as usize);
    set(17, jni_exception_clear as *const () as usize);
    set(18, jni_fatal_error as *const () as usize);
    set(19, jni_push_local_frame as *const () as usize);
    set(20, jni_pop_local_frame as *const () as usize);
    set(21, jni_new_global_ref as *const () as usize);
    set(22, jni_delete_local_ref as *const () as usize);
    set(23, jni_delete_global_ref as *const () as usize);
    set(28, jni_new_object as *const () as usize);
    set(29, jni_new_object_v as *const () as usize);
    set(30, jni_new_object_a as *const () as usize);
    set(24, jni_is_same_object as *const () as usize);
    set(25, jni_new_local_ref as *const () as usize);
    set(26, jni_ensure_local_capacity as *const () as usize);
    set(31, jni_get_object_class as *const () as usize);
    set(32, jni_is_instance_of as *const () as usize);
    set(33, jni_get_method_id as *const () as usize);
    // Appels d'instance : index JNI reels (jni.h) :
    // 34..53 = Call*Method (direct), 54..73 = ...V, 74..93 = ...A
    // Types : Object(34-36), Boolean(37-39), Byte(40-42), Char(43-45),
    // Short(46-48), Int(49-51), Long(52-54), Float(55-57), Double(58-60), Void(61-63)
    // en realite l'ordre exact est donne par jni.h ; on mappe par type.
    // Table construite a partir de jni.h (JNINativeInterface_) :
    // 34..36 ObjectMethod, 37..39 BooleanMethod, 40..42 ByteMethod,
    // 43..45 CharMethod, 46..48 ShortMethod, 49..51 IntMethod,
    // 52..54 LongMethod, 55..57 FloatMethod, 58..60 DoubleMethod, 61..63 VoidMethod
    // (chaque triplet = direct, V, A)
    for i in 34..64 {
        let base = i - 34;
        let kind = base / 3; // 0 object,1 bool,2 byte,3 char,4 short,5 int,6 long,7 float,8 double,9 void
        let variant = base % 3; // 0 direct, 1 V, 2 A
        let is_f32 = kind == 7;
        let is_f64 = kind == 8;
        let f = match (variant, is_f32, is_f64) {
            (0, false, false) => jni_call_instance_ret as *const () as usize,
            (1, false, false) => jni_call_instance_v_ret as *const () as usize,
            (2, false, false) => jni_call_instance_a_ret as *const () as usize,
            (0, true, _) => jni_call_instance_f32 as *const () as usize,
            (1, true, _) => jni_call_instance_v_f32 as *const () as usize,
            (2, true, _) => jni_call_instance_a_f32 as *const () as usize,
            (0, _, true) => jni_call_instance_f64 as *const () as usize,
            (1, _, true) => jni_call_instance_v_f64 as *const () as usize,
            _ => jni_call_instance_a_f64 as *const () as usize,
        };
        set(i, f);
    }
    set(94, jni_get_field_id as *const () as usize);
    set(95, jni_get_object_field as *const () as usize);
    set(96, jni_get_bool_field as *const () as usize);
    for i in 97..102 { set(i, jni_get_prim_field as *const () as usize); }
    set(102, jni_get_object_field_f32 as *const () as usize);
    set(103, jni_get_object_field_f64 as *const () as usize);
    for i in 104..113 { set(i, jni_set_field_noop as *const () as usize); }
    set(113, jni_get_static_method_id as *const () as usize);
    // Statiques : 114..143, 10 types x 3 variantes (direct, V, A)
    for i in 114..144 {
        let base = i - 114;
        let kind = base / 3;
        let variant = base % 3;
        let is_f32 = kind == 7;
        let is_f64 = kind == 8;
        let f = match (variant, is_f32, is_f64) {
            (0, false, false) => jni_call_static_ret as *const () as usize,
            (1, false, false) => jni_call_static_v_ret as *const () as usize,
            (2, false, false) => jni_call_static_a_ret as *const () as usize,
            (0, true, _) => jni_call_static_f32 as *const () as usize,
            (1, true, _) => jni_call_static_v_f32 as *const () as usize,
            (2, true, _) => jni_call_static_a_f32 as *const () as usize,
            (0, _, true) => jni_call_static_f64 as *const () as usize,
            (1, _, true) => jni_call_static_v_f64 as *const () as usize,
            _ => jni_call_static_a_f64 as *const () as usize,
        };
        set(i, f);
    }
    set(144, jni_get_static_field_id as *const () as usize);
    set(145, jni_get_static_object_field as *const () as usize);
    set(146, jni_get_bool_field as *const () as usize);
    for i in 147..152 { set(i, jni_get_prim_field as *const () as usize); }
    set(152, jni_get_object_field_f32 as *const () as usize);
    set(153, jni_get_object_field_f64 as *const () as usize);
    for i in 154..163 { set(i, jni_set_field_noop as *const () as usize); }
    set(164, jni_get_string_length as *const () as usize);
    set(167, jni_new_string_utf as *const () as usize);
    set(168, jni_get_string_utf_length as *const () as usize);
    set(169, jni_get_string_utf_chars as *const () as usize);
    set(170, jni_release_string_utf_chars as *const () as usize);
    set(171, jni_get_array_length as *const () as usize);
    set(176, jni_new_byte_array as *const () as usize);
    set(184, jni_get_byte_array_elements as *const () as usize);
    set(192, jni_release_byte_array_elements as *const () as usize);
    set(200, jni_get_byte_array_region as *const () as usize);
    set(208, jni_set_byte_array_region as *const () as usize);
    set(222, jni_get_primitive_array_critical as *const () as usize);
    set(223, jni_release_primitive_array_critical as *const () as usize);
    set(220, jni_get_string_region as *const () as usize);
    set(221, jni_get_string_utf_region as *const () as usize);
    set(226, jni_new_weak_global_ref as *const () as usize);
    set(227, jni_delete_weak_global_ref as *const () as usize);
    set(229, jni_new_direct_byte_buffer as *const () as usize);
    set(230, jni_get_direct_buffer_address as *const () as usize);
    set(231, jni_get_direct_buffer_capacity as *const () as usize);
    set(232, jni_get_object_ref_type as *const () as usize);
    set(215, jni_register_natives as *const () as usize);
    set(217, jni_monitor_enter as *const () as usize);
    set(218, jni_monitor_exit as *const () as usize);
    set(219, jni_get_java_vm as *const () as usize);
    set(228, jni_exception_check as *const () as usize);
    t
}

/* ------------------------------- JavaVM ---------------------------------- */

unsafe extern "C" fn vm_destroy(_vm: *mut c_void) -> i32 {
    JNI_OK
}
unsafe extern "C" fn vm_attach(_vm: *mut c_void, penv: *mut *mut c_void, _args: *mut c_void) -> i32 {
    if !penv.is_null() {
        *penv = env_ptr();
    }
    JNI_OK
}
unsafe extern "C" fn vm_detach(_vm: *mut c_void) -> i32 {
    JNI_OK
}
unsafe extern "C" fn vm_get_env(
    _vm: *mut c_void,
    penv: *mut *mut c_void,
    version: i32,
) -> i32 {
    log(&format!("GetEnv(version=0x{version:06x})"));
    if !penv.is_null() {
        *penv = env_ptr();
    }
    JNI_OK
}

fn build_vm_table() -> Vec<usize> {
    let mut t = vec![0usize; VM_TABLE_LEN];
    t[3] = vm_destroy as *const () as usize;
    t[4] = vm_attach as *const () as usize;
    t[5] = vm_detach as *const () as usize;
    t[6] = vm_get_env as *const () as usize;
    t[7] = vm_attach as *const () as usize;
    t
}

/* --------------------------- execution isolee ---------------------------- */

#[derive(Debug, Clone)]
pub struct JniOutcome {
    /// 0 si le fils s'est termine normalement, sinon numero de signal.
    pub signal: i32,
    /// Valeur complete retournee par JNI_OnLoad (ex. 0x00010006 = JNI_VERSION_1_6).
    /// Si le fils meurt avant de retourner, code de sortie brut (0..255).
    pub ret: i32,
    /// Vrai si JNI_OnLoad a retourne une version JNI valide (>= 0x00010001).
    pub ok: bool,
}

extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn _exit(code: i32) -> !;
}

fn outcome_from_ret(ret: i32) -> JniOutcome {
    let ok = ret >= 0x0001_0001 && ret <= 0x0001_0006;
    JniOutcome { signal: 0, ret, ok }
}

/// Charge `path`, puis appelle `JNI_OnLoad(vm, NULL)` dans un processus fils.
/// Le fils peut planter sans tuer l'appelant ; le signal est rapporte.
pub fn run_jni_onload(path: &Path) -> Result<JniOutcome, String> {
    let lib = crate::loader::LoadedLib::load(path)?;
    let addr = lib.export_addr("JNI_OnLoad").ok_or("JNI_OnLoad missing from exports")?;
    // Force l'initialisation des tables avant le fork.
    let vm = vm_ptr();
    let _ = env_ptr();
    let f: extern "C" fn(*mut c_void, *mut c_void) -> i32 = unsafe { std::mem::transmute(addr) };
    if std::env::var_os("R4L_JNI_NOFORK").is_some() {
        // Mode debug : execution dans le processus courant (pour gdb).
        log(&format!("JNI_OnLoad @ {addr:#x}, vm={vm:p}, env={:p}", env_ptr()));
        let n = unsafe { lib.run_init() };
        log(&format!("{n} ELF constructor(s) executed, calling JNI_OnLoad"));
        let r = f(vm, std::ptr::null_mut());
        log(&format!("JNI_OnLoad returned {r:#x}"));
        return Ok(outcome_from_ret(r));
    }
    let mut fds = [-1i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return Err("pipe failed".into());
    }
    let pid = unsafe { fork() };
    if pid < 0 {
        unsafe { close(fds[0]); close(fds[1]); }
        return Err("fork failed".into());
    }
    if pid == 0 {
        unsafe { close(fds[0]); }
        let n = unsafe { lib.run_init() };
        log(&format!("{n} ELF constructor(s) executed, calling JNI_OnLoad"));
        let r = f(vm, std::ptr::null_mut());
        let bytes = r.to_ne_bytes();
        unsafe {
            let _ = write(fds[1], bytes.as_ptr() as *const c_void, bytes.len());
            close(fds[1]);
            _exit(0);
        }
    }
    unsafe { close(fds[1]); }
    let mut ret = 0i32;
    let mut got = 0usize;
    unsafe {
        let n = read(fds[0], &mut ret as *mut i32 as *mut c_void, 4);
        close(fds[0]);
        if n > 0 { got = n as usize; }
    }
    let mut status = 0i32;
    unsafe { waitpid(pid, &mut status, 0); }
    let sig = status & 0x7f;
    let code = (status >> 8) & 0xff;
    let code_signed = if code >= 128 { code - 256 } else { code };
    if sig != 0 {
        log(&format!("JNI_OnLoad: child died with signal {sig}"));
        return Ok(JniOutcome { signal: sig, ret: code_signed, ok: false });
    }
    if got == 4 {
        log(&format!("JNI_OnLoad returned {ret:#x}"));
        return Ok(outcome_from_ret(ret));
    }
    log(&format!("JNI_OnLoad: child exited early (exit {code_signed})"));
    Ok(JniOutcome { signal: 0, ret: code_signed, ok: false })
}

/* ------------------------ GameActivity initialize ------------------------ */


/// Comptes rendus de l'initialisation native de GameActivity.
#[derive(Debug, Clone)]
pub struct ActivityOutcome {
    /// 0 si le fils s'est termine normalement, sinon numero de signal.
    pub signal: i32,
    /// Valeur retournee par initializeNativeCode (pointeur GameActivity*).
    pub ret: i64,
    /// Vrai si le fils a ecrit un resultat (l'appel est revenu).
    pub completed: bool,
}

/* --------------------------- Cookies persistants --------------------------- */

/// Racine de travail runtime (surchargee par R4L_ROOT, defaut /tmp/r4l).
fn engine_root() -> String {
    match std::env::var("R4L_ROOT") {
        Ok(v) if !v.is_empty() => v.trim_end_matches('/').to_string(),
        _ => "/tmp/r4l".to_string(),
    }
}

fn engine_path(rel: &str) -> String {
    format!("{}/{}", engine_root(), rel.trim_start_matches('/'))
}

/// Emplacement par defaut du fichier de cookies. Hors de /tmp pour survivre
/// aux redemarrages ; R4L_COOKIE_FILE reste prioritaire.
fn default_cookie_path() -> String {
    if let Ok(p) = std::env::var("R4L_COOKIE_FILE") {
        if !p.is_empty() {
            return p;
        }
    }
    if let Ok(x) = std::env::var("XDG_DATA_HOME") {
        if !x.is_empty() {
            return format!("{x}/roblox4linux/cookies");
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            return format!("{h}/.local/share/roblox4linux/cookies");
        }
    }
    "/tmp/r4l/cookies".to_string()
}

fn cookie_domains() -> Vec<String> {
    match std::env::var("R4L_COOKIE_DOMAINS") {
        Ok(v) if !v.is_empty() => v.split(',').map(|x| x.trim().to_string()).collect(),
        _ => vec!["https://www.roblox.com".to_string()],
    }
}

/// Convertit la sortie de nativeGetCookiesInNetscapeFormat (lignes separees par
/// `;`, champs par tabulation) au format `nom=valeur; nom2=valeur2` attendu
/// par nativeSetMultipleCookies (le domaine est passe separement). Les
/// attributs Domain/Path ne doivent pas etre inclus : le parseur du moteur
/// les prendrait pour des cookies nommes "Domain"/"Path".
fn netscape_to_cookie_header(raw: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for entry in raw.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let f: Vec<&str> = entry.split('\t').collect();
        if f.len() != 6 && f.len() != 7 {
            continue;
        }
        let name = f[5].trim();
        if name.is_empty() {
            continue;
        }
        let value = if f.len() == 7 { f[6].trim() } else { "" };
        out.push(format!("{name}={value}"));
    }
    out.join("; ")
}

fn load_cookie_file(path: &str) -> Option<String> {
    let explicit = std::env::var("R4L_COOKIE_FILE").map(|v| !v.is_empty()).unwrap_or(false);
    let mut candidates: Vec<String> = vec![path.to_string()];
    if !explicit && path != "/tmp/r4l/cookies" {
        // Ancien emplacement : migration transparente.
        candidates.push("/tmp/r4l/cookies".to_string());
    }
    for p in candidates {
        let Ok(s) = std::fs::read_to_string(&p) else { continue };
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        let header = if s.contains('\t') {
            netscape_to_cookie_header(s)
        } else {
            s.to_string()
        };
        if !header.is_empty() {
            log(&format!("cookies loaded from {p} ({} bytes)", header.len()));
            return Some(header);
        }
    }
    None
}

fn write_cookie_file(path: &str, data: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp = format!("{path}.tmp.{}", std::process::id());
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(data.as_bytes())?;
    f.write_all(b"\n")?;
    let _ = f.sync_all();
    drop(f);
    std::fs::rename(&tmp, path)?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

/// Demande au moteur son cookie jar courant au format Netscape.
fn engine_cookies_netscape(lib: &crate::loader::LoadedLib, env: *mut c_void, domain: &str) -> Option<String> {
    let addr = lib.export_addr("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeGetCookiesInNetscapeFormat")?;
    let cls = make_class("com/roblox/engine/jni/NativeSettingsInterface");
    let d = new_pinned_string(domain);
    let f: extern "C" fn(*mut c_void, usize, usize) -> usize = unsafe { std::mem::transmute(addr) };
    COOKIE_LOG_SENSITIVE.store(true, Ordering::SeqCst);
    let h = f(env, cls, d);
    COOKIE_LOG_SENSITIVE.store(false, Ordering::SeqCst);
    if h == 0 {
        return None;
    }
    let text = {
        let g = strings().lock().unwrap();
        g.get(&h).map(|v| {
            let end = v.iter().position(|&b| b == 0).unwrap_or(v.len());
            String::from_utf8_lossy(&v[..end]).into_owned()
        })
    };
    release_handle(h);
    text
}

/// Exporte les cookies (mis a jour par le moteur, .ROBLOSECURITY rafraichi
/// compris) vers le fichier de session pour le prochain lancement.
fn persist_engine_cookies(lib: &crate::loader::LoadedLib, env: *mut c_void, domains: &[String], path: &str) -> bool {
    let mut parts: Vec<String> = Vec::new();
    for domain in domains {
        if let Some(raw) = engine_cookies_netscape(lib, env, domain) {
            let header = if raw.contains('\t') {
                netscape_to_cookie_header(&raw)
            } else {
                raw.trim().to_string()
            };
            if !header.is_empty() {
                parts.push(header);
            }
        }
    }
    if parts.is_empty() {
        return false;
    }
    let data = parts.join("; ");
    if let Ok(old) = std::fs::read_to_string(path) {
        if old.trim() == data {
            return true;
        }
    }
    match write_cookie_file(path, &data) {
        Ok(()) => {
            log(&format!("session cookies exported to {path} ({} bytes)", data.len()));
            true
        }
        Err(e) => {
            log(&format!("failed to export cookies to {path}: {e}"));
            false
        }
    }
}

fn activity_child(lib: &crate::loader::LoadedLib, onload: usize, init_addr: usize, vm: *mut c_void) -> i64 {
    // Expose les exports natifs de NativeGLInterface/NativeInputInterface sous
    // leur nom court (comme le fait RegisterNatives) pour pouvoir les rappeler
    // depuis les callbacks Java simules (ex: nativeOnFragmentStop).
    {
        let mut nm = natives().lock().unwrap();
        for name in [
            "nativeOnFragmentStop", "nativeOnFragmentStart",
            "nativeOnExperienceSessionPause", "nativeOnExperienceSessionResume",
            "nativeAppBridgeStartLuaAppDM",
            "nativeAppBridgeV2UpdateSurfaceAppWithPlatformParams",
            "nativeAppBridgeV2LeaveGame",
            "nativeAppBridgeV2DestroyApp",
        ] {
            let sym = format!("Java_com_roblox_engine_jni_NativeGLInterface_{name}");
            if let Some(a) = lib.export_addr(&sym) {
                nm.insert(name.to_string(), a);
            }
        }
    }
    let n = unsafe { lib.run_init() };
    log(&format!("{n} ELF constructor(s) executed"));
    let f_onload: extern "C" fn(*mut c_void, *mut c_void) -> i32 = unsafe { std::mem::transmute(onload) };
    let r_load = f_onload(vm, std::ptr::null_mut());
    log(&format!("JNI_OnLoad -> {r_load:#x}"));
    if let Ok(spec) = std::env::var("R4L_POKE_FLAGS") {
        // Debug : lecture/ecriture de drapeaux internes (octets) apres init.
        for tok in spec.split(',') {
            let tok = tok.trim();
            let (vs, val) = match tok.split_once('=') {
                Some((a, b)) => (a, Some(b)),
                None => (tok, None),
            };
            let Ok(va) = u64::from_str_radix(vs.trim_start_matches("0x"), 16) else { continue };
            let p = (lib.bias as usize).wrapping_add(va as usize) as *mut u8;
            let old = unsafe { std::ptr::read_volatile(p) };
            let newv = match val {
                Some(v) => v.parse::<u8>().unwrap_or(1),
                None => old,
            };
            if val.is_some() { unsafe { std::ptr::write_volatile(p, newv) }; }
            log(&format!("poke {va:#x}: {old} -> {}", unsafe { std::ptr::read_volatile(p) }));
        }
    }
    let env = env_ptr();
    // La couche Java (Application.onCreate / startup) transmet les repertoires
    // de stockage au moteur via NativeSettingsInterface avant initializeNativeCode.
    // Sans eux, RbxStorage echoue ("Failed to get cache directory") et les
    // patches OTA (DataModelPatch) ne sont jamais charges.
    {
        let settings_cls = make_class("com/roblox/engine/jni/NativeSettingsInterface");
        let cache_dir = engine_path("cache");
        let files_dir = engine_path("files");
        let external_dir = engine_path("external");
        for (fn_name, dir) in [
            ("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeSetCacheDirectory", cache_dir.as_str()),
            ("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeSetFilesDirectory", files_dir.as_str()),
            ("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeSetExternalDirectory", external_dir.as_str()),
        ] {
            if let Some(addr) = lib.export_addr(fn_name) {
                let _ = std::fs::create_dir_all(dir);
                let s = new_pinned_string(dir);
                let f: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr) };
                log(&format!("native call {fn_name}({dir})"));
                f(env, settings_cls, s);
                log(&format!("{fn_name} finished"));
            } else {
                log(&format!("{fn_name} missing from exports"));
            }
        }
        // La couche Java (rg.a1.X0) transmet les URLs de base au moteur avant
        // nativeSetMultipleCookies ; le moteur s'en sert pour valider les domaines.
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeSetBaseUrl") {
            let u1 = new_pinned_string("https://www.roblox.com");
            let u2 = new_pinned_string("https://api.roblox.com");
            let f: extern "C" fn(*mut c_void, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
            log("native call nativeSetBaseUrl(https://www.roblox.com, https://api.roblox.com)");
            f(env, settings_cls, u1, u2);
            log("nativeSetBaseUrl finished");
        }
        // Le moteur cherche le bundle de CA embarque dans <filesDir>/exe/cacert.pem
        // et <filesDir>/exe/ssl/cacert.pem (sinon "Failed to load embedded CA
        // certificates" et TLS echoue).
        let ssl_dir = engine_path("files/exe/ssl");
        let _ = std::fs::create_dir_all(&ssl_dir);
        let srcs = [
            engine_path("assets/assets/ssl/cacert.pem"),
            engine_path("assets/ssl/cacert.pem"),
            engine_path("assets/assets/content/ssl/cacert.pem"),
        ];
        for src in srcs.iter() {
            if Path::new(src).exists() {
                for dst in [engine_path("files/exe/cacert.pem"), engine_path("files/exe/ssl/cacert.pem")] {
                    match std::fs::copy(src, &dst) {
                        Ok(n) => log(&format!("cacert.pem copied from {src} to {dst} ({n} bytes)")),
                        Err(e) => log(&format!("failed to copy cacert.pem to {dst}: {e}")),
                    }
                }
                break;
            }
        }
    }
    let activity = next_handle();
    object_classes().lock().unwrap().insert(activity, "com/google/androidgamesdk/GameActivity".to_string());
    let data_dir_path = std::env::var("R4L_DATA_DIR").unwrap_or_else(|_| engine_path("files"));
    let obb_dir_path = std::env::var("R4L_OBB_DIR").unwrap_or_else(|_| engine_path("obb"));
    let _ = std::fs::create_dir_all(&data_dir_path);
    let _ = std::fs::create_dir_all(&obb_dir_path);
    let data_dir = new_pinned_string(&data_dir_path);
    let obb_dir = new_pinned_string(&obb_dir_path);
    let ext_dir_path = engine_path("external");
    let ext_dir = new_pinned_string(&ext_dir_path);
    let am = match crate::stubs::lookup("AAssetManager_fromJava") {
        Some(a) => {
            let f: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = unsafe { std::mem::transmute(a) };
            f(env, std::ptr::null_mut())
        }
        None => std::ptr::null_mut(),
    };
    let cfg = match crate::stubs::lookup("AConfiguration_new") {
        Some(a) => {
            let f: extern "C" fn() -> *mut c_void = unsafe { std::mem::transmute(a) };
            f()
        }
        None => std::ptr::null_mut(),
    };
    log(&format!("call initializeNativeCode(env={env:p}, am={am:p}, cfg={cfg:p})"));
    let f_init: extern "C" fn(*mut c_void, usize, usize, usize, usize, *mut c_void, usize, *mut c_void) -> i64 =
        unsafe { std::mem::transmute(init_addr) };
    let ret = f_init(env, activity, data_dir, obb_dir, ext_dir, am, 0, cfg);
    log(&format!("initializeNativeCode returned {ret:#x}"));
    // Les cookies sont transmis apres l'initialisation native (comme le fait
    // la couche Java une fois le moteur pret), pour que le client HTTP soit
    // initialise et que les cookies soient repris dans son moteur de cookies.
    if ret != 0 {
        let settings_cls = make_class("com/roblox/engine/jni/NativeSettingsInterface");
        // Cookies Roblox : la couche Java (rg.a1.T0) lit le cookie jar puis
        // appelle nativeSetMultipleCookies(domaine, cookies). On reinjecte ici
        // la session exportee par r4l lors d'un lancement precedent
        // (R4L_COOKIE_FILE) ; au premier lancement, l'utilisateur se connecte
        // directement dans l'interface Roblox et les cookies sont reexportes.
        let cookie_path = default_cookie_path();
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeSettingsInterface_nativeSetMultipleCookies") {
            if let Some(cookies) = load_cookie_file(&cookie_path) {
                let domains = cookie_domains();
                for domain in domains.iter() {
                    let d = new_pinned_string(domain);
                    let c = new_pinned_string(&cookies);
                    let f: extern "C" fn(*mut c_void, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
                    log(&format!("native call nativeSetMultipleCookies({domain}, {} bytes)", cookies.len()));
                    f(env, settings_cls, d, c);
                    log("nativeSetMultipleCookies finished");
                }
            } else {
                log(&format!("cookies not found ({cookie_path}), starting unauthenticated"));
            }
        }
    }
    if ret != 0 {
        for stage in ["onStartNative", "onResumeNative"] {
            if let Some(addr) = native_ptr(stage) {
                let f: extern "C" fn(*mut c_void, usize, i64) = unsafe { std::mem::transmute(addr) };
                log(&format!("call {stage}({ret:#x})"));
                f(env, activity, ret);
                log(&format!("{stage} finished"));
            }
        }
        // Surface simulee : Java appelle onSurfaceCreated puis onSurfaceChanged
        // quand la SurfaceView est prete.
        let surface = next_handle();
        object_classes().lock().unwrap().insert(surface, "android/view/Surface".to_string());
        if let Some(addr) = native_ptr("onSurfaceCreatedNative") {
            let f: extern "C" fn(*mut c_void, usize, i64, usize) = unsafe { std::mem::transmute(addr) };
            log(&format!("call onSurfaceCreatedNative({ret:#x}, surface={surface:#x})"));
            f(env, activity, ret, surface);
            log("onSurfaceCreatedNative finished");
        }
        if let Some(addr) = native_ptr("onSurfaceChangedNative") {
            let f: extern "C" fn(*mut c_void, usize, i64, usize, i32, i32, i32) =
                unsafe { std::mem::transmute(addr) };
            log(&format!("call onSurfaceChangedNative({ret:#x}, surface={surface:#x}, 1280x720)"));
            f(env, activity, ret, surface, 1, 1280, 720);
            log("onSurfaceChangedNative finished");
        }
        if let Some(addr) = native_ptr("onSurfaceRedrawNeededNative") {
            let f: extern "C" fn(*mut c_void, usize, i64, usize) = unsafe { std::mem::transmute(addr) };
            log(&format!("call onSurfaceRedrawNeededNative({ret:#x}, surface={surface:#x})"));
            f(env, activity, ret, surface);
            log("onSurfaceRedrawNeededNative finished");
        }
        // Couche Java simulee : la partie Java de Roblox (uh/f, uh/j0)
        // appelle les methodes natives de NativeGLInterface pour demarrer
        // l'AppBridge puis l'application.
        let bridge_cls = make_class("com/roblox/engine/jni/NativeGLInterface");
        let call_void0 = |lib: &crate::loader::LoadedLib, name: &str| {
            if let Some(addr) = lib.export_addr(name) {
                let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
                log(&format!("native call {name}()"));
                f(env, bridge_cls);
                log(&format!("{name}() finished"));
                true
            } else {
                log(&format!("{name} missing from exports"));
                false
            }
        };
        // La couche Java Roblox (com.roblox.client.flags.b.f) initialise les
        // FFlags natifs avant de demarrer le moteur.
        if let Some(addr) = lib.export_addr("Java_com_roblox_client_flags_FlagJniInterface_nativeInitializeNativeFlags") {
            let f: extern "C" fn(*mut c_void, usize, usize) -> usize = unsafe { std::mem::transmute(addr) };
            let flag_cls = make_class("com/roblox/client/flags/FlagJniInterface");
            let arr = make_object("[Ljava/lang/String;");
            log("native call FlagJniInterface.nativeInitializeNativeFlags([])");
            let flag_res = f(env, flag_cls, arr);
            log(&format!("nativeInitializeNativeFlags -> {flag_res:#x}"));
        }
        // La couche Java charge les ClientSettings (JSON de flags) avant
        // nativeGameGlobalInit : sans cela, le flag "flags loaded" reste a 0
        // et le TaskScheduler refuse de s'initialiser.
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeInitClientSettingsSigned") {
            let f: extern "C" fn(*mut c_void, usize, usize, usize, usize, usize) -> i32 =
                unsafe { std::mem::transmute(addr) };
            // Surcharges locales de FFlags (equivalent Android de
            // /data/local/tmp/ClientAppSettings.json, lu par la couche Java
            // uj.a et transmis en 3e argument).
            let overrides_src = std::env::var("R4L_FFLAGS_JSON").ok().or_else(|| {
                std::fs::read_to_string("/data/local/tmp/ClientAppSettings.json").ok()
            });
            // ClientSettings signes : par defaut on charge le cache de flags
            // completes (format applicationSettings) s'il est present, sinon
            // un objet vide. Cela active notamment RbxTransport.
            // Priorite : fichier explicite R4L_CLIENT_SETTINGS_FILE, sinon
            // payload complet embarque dans le binaire (config/flags_full_phase0.json).
            let settings_src = std::env::var("R4L_CLIENT_SETTINGS_FILE")
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok());
            let mut settings_from_embedded = false;
            let settings_owned = match settings_src.as_deref().map(str::trim) {
                Some(s) if s.starts_with('{') => {
                    log(&format!("application ClientSettings passed ({} bytes)", s.len()));
                    s.to_string()
                }
                _ => {
                    settings_from_embedded = true;
                    log(&format!("default embedded ClientSettings ({} bytes)", DEFAULT_CLIENT_SETTINGS.len()));
                    DEFAULT_CLIENT_SETTINGS.to_string()
                }
            };
            let settings_json: &str = if settings_from_embedded {
                DEFAULT_CLIENT_SETTINGS
            } else {
                settings_owned.as_str()
            };
            let _ = &settings_owned;
            let settings = new_pinned_string(settings_json);
            let empty = new_pinned_string("");
            let overrides = match overrides_src.as_deref().map(str::trim) {
                Some(s) if !s.is_empty() => {
                    log(&format!("local FFlags passed ({} bytes)", s.len()));
                    new_pinned_string(s)
                }
                _ => empty,
            };
            log("native call nativeInitClientSettingsSigned(settings, \"\", overrides, \"\")");
            let r = f(env, bridge_cls, settings, empty, overrides, empty);
            log(&format!("nativeInitClientSettingsSigned -> {r}"));
            if let Some(addr2) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativePostClientSettingsLoadedInitialization3") {
                let f2: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr2) };
                let list = make_object("java/util/ArrayList");
                log(&format!("native call nativePostClientSettingsLoadedInitialization3({list:#x})"));
                f2(env, bridge_cls, list);
                log("nativePostClientSettingsLoadedInitialization3 finished");
            }
            if let Some(addr3) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativePassCurrentDisplayRefreshRate") {
                let f3: extern "C" fn(*mut c_void, usize, f32) = unsafe { std::mem::transmute(addr3) };
                f3(env, bridge_cls, 60.0);
                log("nativePassCurrentDisplayRefreshRate(60) finished");
            }
            if let Some(addr4) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeUpdateAdapterInit") {
                let f4: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr4) };
                f4(env, bridge_cls);
                log("nativeUpdateAdapterInit finished");
            }
        }
        call_void0(lib, "Java_com_roblox_engine_jni_NativeGLInterface_nativeGameGlobalInit");
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2InitWithParams") {
            let f: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr) };
            let init_params = make_object("com/roblox/engine/jni/autovalue/InitParams");
            log(&format!("native call nativeAppBridgeV2InitWithParams({init_params:#x})"));
            f(env, bridge_cls, init_params);
            log("nativeAppBridgeV2InitWithParams finished");
        }
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2StartAppWithParams") {
            let f: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr) };
            let mut start_app = make_object("com/roblox/engine/jni/autovalue/StartAppParams");
            // Le getter surface() doit renvoyer la surface simulee.
            let _ = &mut start_app;
            log(&format!("native call nativeAppBridgeV2StartAppWithParams({start_app:#x})"));
            f(env, bridge_cls, start_app);
            log("nativeAppBridgeV2StartAppWithParams finished");
        }
        // En Java, l'activite appelle nativeAppBridgeStartLuaAppDM() pour
        // initialiser la LuaApp (chargement du DataModelPatch verifie).
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeStartLuaAppDM") {
            let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
            log("native call nativeAppBridgeStartLuaAppDM()");
            f(env, bridge_cls);
            log("nativeAppBridgeStartLuaAppDM() finished");
        }
        let pp = make_object("com/roblox/engine/jni/model/PlatformParams");
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2UpdateSurfaceAppWithPlatformParams") {
            let f: extern "C" fn(*mut c_void, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
            log(&format!("native call UpdateSurfaceAppWithPlatformParams(surface, {pp:#x})"));
            f(env, bridge_cls, surface, pp);
            log("UpdateSurfaceAppWithPlatformParams finished");
        }
        // Par defaut on s'arrete a la LuaApp (menu d'accueil), comme le vrai
        // client au demarrage. R4L_START_GAME=1 lance une experience (place
        // R4L_PLACE_ID, defaut 1818).
        let sg_delay: Option<u64> = std::env::var("R4L_START_GAME_DELAY").ok().and_then(|v| v.parse().ok());
        if std::env::var("R4L_START_GAME").is_ok() && sg_delay.is_none() {
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2StartGameWithParam") {
            let f: extern "C" fn(*mut c_void, usize, usize) -> i32 = unsafe { std::mem::transmute(addr) };
            let start_game = make_object("com/roblox/engine/jni/autovalue/StartGameParams");
            log(&format!("native call nativeAppBridgeV2StartGameWithParam({start_game:#x})"));
            let r = f(env, bridge_cls, start_game);
            log(&format!("nativeAppBridgeV2StartGameWithParam -> {r}"));
        }
        // En Java (uh/j0.G), quand la surface est prete et que graphicsStarted
        // est faux, l'application appelle ResumeGameWithPlatformParams pour
        // demarrer le rendu.
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2ResumeGameWithPlatformParams") {
            let f: extern "C" fn(*mut c_void, usize, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
            log(&format!("native call ResumeGameWithPlatformParams(surface, {pp:#x}, activity={activity:#x})"));
            f(env, bridge_cls, surface, pp, activity);
            log("ResumeGameWithPlatformParams finished");
        }
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams") {
            let f: extern "C" fn(*mut c_void, usize, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
            log(&format!("native call UpdateSurfaceGameWithPlatformParams(surface, {pp:#x}, activity={activity:#x})"));
            f(env, bridge_cls, surface, pp, activity);
            log("UpdateSurfaceGameWithPlatformParams finished");
        }
        }
        // Re-notifie la surface apres StartApp (comme le ferait le
        // framework Android lors du premier frame).
        {
            if let Some(addr) = native_ptr("onSurfaceChangedNative") {
                let f: extern "C" fn(*mut c_void, usize, i64, usize, i32, i32, i32) =
                    unsafe { std::mem::transmute(addr) };
                log("re-onSurfaceChangedNative apres StartApp");
                f(env, activity, ret, surface, 1, 1280, 720);
            }
            if let Some(addr) = native_ptr("onSurfaceRedrawNeededNative") {
                let f: extern "C" fn(*mut c_void, usize, i64, usize) = unsafe { std::mem::transmute(addr) };
                log("re-onSurfaceRedrawNeededNative apres StartApp");
                f(env, activity, ret, surface);
            }
        }
        // Pompe les messages natifs destines au thread principal (en Java,
        // c'est le Handler/Choreographer du thread UI qui appelle cela).
        let hold_secs = std::env::var("R4L_HOLD").ok().and_then(|v| v.parse::<u32>().ok());
        if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeCallMessagesFromMainThread") {
                let pump: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
                match hold_secs {
                    Some(s) if s > 0 => log(&format!("pumping nativeCallMessagesFromMainThread for {s}s")),
                    _ => log("pumping nativeCallMessagesFromMainThread until the window is closed"),
                }
                let input_cls = make_class("com/roblox/engine/jni/NativeInputInterface");
                let key_f: Option<extern "C" fn(*mut c_void, usize, u8, i32, i32, u8)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativePassKeyEvent")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let move_f: Option<extern "C" fn(*mut c_void, usize, f32, f32, f32, f32)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeInputInterface_nativePassMouseMove")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let btn_f: Option<extern "C" fn(*mut c_void, usize, f32, f32, u8, i32)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeInputInterface_nativePassMouseButton")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let wheel_f: Option<extern "C" fn(*mut c_void, usize, f32, f32, f32)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeInputInterface_nativePassMouseWheel")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let pass_text_f: Option<extern "C" fn(*mut c_void, usize, u64, usize, u8, i32)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativePassText")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let return_f: Option<extern "C" fn(*mut c_void, usize, u64)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeReturnPressedFromOnScreenKeyboard")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let release_f: Option<extern "C" fn(*mut c_void, usize, u64)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeReleaseFocus")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let sync_f: Option<extern "C" fn(*mut c_void, usize, usize, i32)> = lib
                    .export_addr("Java_com_roblox_engine_jni_NativeGLInterface_syncTextboxTextAndCursorPosition2")
                    .map(|a| unsafe { std::mem::transmute(a) });
                let sync_text = |text: &str| {
                    if let Some(f) = sync_f {
                        let js = new_pinned_string(text);
                        let cursor = text.encode_utf16().count() as i32;
                        if std::env::var_os("R4L_TEXT_DEBUG").is_some() {
                            log(&format!("syncTextboxTextAndCursorPosition2({:?}, cursor={cursor})", text));
                        }
                        f(env, bridge_cls, js, cursor);
                    }
                    text_overlay_set(text);
                };
                let send_text = |id: u64, text: &str, pressed: bool| {
                    if let Some(f) = pass_text_f {
                        let js = new_pinned_string(text);
                        let cursor = text.encode_utf16().count() as i32;
                        if std::env::var_os("R4L_TEXT_DEBUG").is_some() {
                            log(&format!("nativePassText(id={id:#x}, {} chars, cursor={cursor}, pressed={pressed}, text={:?})", text.chars().count(), text));
                        } else {
                            log(&format!("nativePassText(id={id:#x}, {} chars, cursor={cursor}, pressed={pressed})", text.chars().count()));
                        }
                        f(env, bridge_cls, id, js, pressed as u8, cursor);
                    }
                };
                let t0 = std::time::Instant::now();
                let dump_addrs: Vec<(String, u64)> = std::env::var("R4L_DUMP_FLAGS")
                    .ok()
                    .map(|v| {
                        v.split(',')
                            .filter_map(|t| {
                                let t = t.trim();
                                let (n, a) = match t.split_once('=') {
                                    Some((a, b)) => (a.to_string(), b.to_string()),
                                    None => (t.to_string(), t.to_string()),
                                };
                                u64::from_str_radix(a.trim_start_matches("0x"), 16).ok().map(|x| (n, x))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let late_pokes: Vec<(u64, u64)> = std::env::var("R4L_POKE_LATE")
                    .ok()
                    .map(|v| {
                        v.split(',')
                            .filter_map(|t| {
                                let (a, val) = t.trim().split_once('=')?;
                                let a = u64::from_str_radix(a.trim().trim_start_matches("0x"), 16).ok()?;
                                let val = if let Some(h) = val.trim().strip_prefix("0x") {
                                    u64::from_str_radix(h, 16).ok()?
                                } else {
                                    val.trim().parse::<u64>().ok()?
                                };
                                Some((a, val))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let mut last_dump = std::time::Instant::now() - std::time::Duration::from_secs(5);
                let mut last_poke = std::time::Instant::now() - std::time::Duration::from_secs(5);
                let mut last_cookie_save = std::time::Instant::now();
                let mut sg_done = false;
                STOP_SIGNAL.store(false, Ordering::SeqCst);
                {
                    extern "C" { fn signal(sig: i32, handler: usize) -> usize; }
                    unsafe {
                        signal(1, r4l_signal_stop as usize);   // SIGHUP
                        signal(2, r4l_signal_stop as usize);   // SIGINT (Ctrl-C)
                        signal(15, r4l_signal_stop as usize);  // SIGTERM
                    }
                }
                loop {
                    if STOP_SIGNAL.load(Ordering::SeqCst) {
                        log("signal received: clean shutdown");
                        break;
                    }
                    // Export periodique du cookie jar : le moteur fait tourner
                    // .ROBLOSECURITY pendant la session ; sans sauvegarde, le
                    // fichier de login devient obsolete au lancement suivant.
                    if last_cookie_save.elapsed().as_secs() >= 5 {
                        last_cookie_save = std::time::Instant::now();
                        let _ = persist_engine_cookies(lib, env, &cookie_domains(), &default_cookie_path());
                    }
                    // Reprise apres Leave : rejoue le cycle de vie
                    // Activity.recreate() (retour a MainGameActivity).
                    {
                        let due = {
                            let mut slot = leave_restart_slot().lock().unwrap();
                            match *slot {
                                Some(t) if std::time::Instant::now() >= t => { *slot = None; true }
                                _ => false,
                            }
                        };
                        if due {
                            // Sans DestroyApp + re-Init, la LuaApp s'affiche mais
                            // le bus d'evenements de l'UI reste attache a
                            // l'ancienne session et le clic Play n'emet plus de
                            // demande de lancement d'experience.
                            log("leave: replaying Activity.recreate() lifecycle");
                            // Equivalent Java de uh.j0.t() : signale au moteur que
                            // la session de jeu est terminee (stopDataModel GAME).
                            if std::env::var("R4L_LEAVE_NATIVE").map(|v| v != "0").unwrap_or(true) {
                                if let Some(addr) = native_ptr("nativeAppBridgeV2LeaveGame") {
                                    let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
                                    log("leave: nativeAppBridgeV2LeaveGame()");
                                    f(env, bridge_cls);
                                    log("leave: nativeAppBridgeV2LeaveGame() finished");
                                }
                            }
                            if let Some(addr) = native_ptr("nativeAppBridgeV2DestroyApp") {
                                let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
                                log("leave: nativeAppBridgeV2DestroyApp()");
                                f(env, bridge_cls);
                                log("leave: nativeAppBridgeV2DestroyApp() finished");
                            }
                            if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2InitWithParams") {
                                let f: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr) };
                                let init_params = make_object("com/roblox/engine/jni/autovalue/InitParams");
                                log(&format!("leave: nativeAppBridgeV2InitWithParams({init_params:#x})"));
                                f(env, bridge_cls, init_params);
                                log("leave: nativeAppBridgeV2InitWithParams finished");
                            }
                            if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2StartAppWithParams") {
                                let f: extern "C" fn(*mut c_void, usize, usize) = unsafe { std::mem::transmute(addr) };
                                let start_app = make_object("com/roblox/engine/jni/autovalue/StartAppParams");
                                log(&format!("leave: nativeAppBridgeV2StartAppWithParams({start_app:#x})"));
                                f(env, bridge_cls, start_app);
                                log("leave: nativeAppBridgeV2StartAppWithParams finished");
                            }
                            log("leave: reinitializing LuaApp (nativeAppBridgeStartLuaAppDM)");
                            if let Some(addr) = native_ptr("nativeAppBridgeStartLuaAppDM") {
                                let f: extern "C" fn(*mut c_void, usize) = unsafe { std::mem::transmute(addr) };
                                f(env, bridge_cls);
                                log("leave: nativeAppBridgeStartLuaAppDM finished");
                            }
                            if std::env::var("R4L_LEAVE_SURFACE").map(|v| v != "0").unwrap_or(true) {
                                if let Some(addr) = native_ptr("nativeAppBridgeV2UpdateSurfaceAppWithPlatformParams") {
                                    let f: extern "C" fn(*mut c_void, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
                                    log("leave: UpdateSurfaceAppWithPlatformParams");
                                    f(env, bridge_cls, surface, pp);
                                    log("leave: UpdateSurfaceAppWithPlatformParams finished");
                                }
                            }
                        }
                    }
                    if let Some(d) = sg_delay {
                        if !sg_done && t0.elapsed().as_secs() >= d {
                            sg_done = true;
                            if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2StartGameWithParam") {
                                let f: extern "C" fn(*mut c_void, usize, usize) -> i32 = unsafe { std::mem::transmute(addr) };
                                let start_game = make_object("com/roblox/engine/jni/autovalue/StartGameParams");
                                log(&format!("deferred native call nativeAppBridgeV2StartGameWithParam({start_game:#x})"));
                                let r = f(env, bridge_cls, start_game);
                                log(&format!("nativeAppBridgeV2StartGameWithParam differe -> {r}"));
                            }
                        }
                    }
                    if !late_pokes.is_empty() && last_poke.elapsed().as_millis() >= 250 {
                        last_poke = std::time::Instant::now();
                        for (va, val) in &late_pokes {
                            let p = (lib.bias as usize).wrapping_add(*va as usize) as *mut u8;
                            unsafe { std::ptr::write_volatile(p as *mut u64, *val) };
                        }
                    }
                    pump(env, bridge_cls);
                    // Sur Android, c'est le Looper du thread UI qui traite les
                    // messages de GameActivity (fd enregistres par ALooper_addFd
                    // pendant initializeNativeCode). Sans cela, les evenements
                    // de surface (redimensionnement) ne sont jamais dispatchés.
                    for _ in 0..32 {
                        let r = unsafe {
                            ALooper_pollOnce(0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                        };
                        if r == -3 || r == -4 {
                            break;
                        }
                    }
                    // Redimensionnement de la fenetre hote : notifier le moteur
                    // comme le ferait Android (onSurfaceChangedNative + redraw).
                    {
                        let mut ww: i32 = 0;
                        let mut hh: i32 = 0;
                        unsafe { r4l_gfx_get_size(&mut ww, &mut hh) };
                        if ww > 0 && hh > 0 {
                            // Taille initiale transmise par onSurfaceChangedNative.
                            static LAST_DIM: std::sync::atomic::AtomicU64 =
                                std::sync::atomic::AtomicU64::new((1280u64 << 32) | 720u64);
                            let cur = ((ww as u64) << 32) | (hh as u32 as u64);
                            let prev = LAST_DIM.swap(cur, std::sync::atomic::Ordering::Relaxed);
                            if prev != cur {
                                eprintln!("[r4l:in] window resize -> {ww}x{hh}");
                                // Cote Java, Roblox rappelle updateSurface() ->
                                // nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams :
                                // c'est ce qui transmet la nouvelle ANativeWindow au
                                // gestionnaire EGL, qui recree sa surface et met a jour
                                // les dimensions de rendu.
                                if let Some(addr) = lib.export_addr("Java_com_roblox_engine_jni_NativeGLInterface_nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams") {
                                    let f: extern "C" fn(*mut c_void, usize, usize, usize, usize) = unsafe { std::mem::transmute(addr) };
                                    log(&format!("resize: UpdateSurfaceGameWithPlatformParams(surface, {pp:#x}, activity={activity:#x})"));
                                    f(env, bridge_cls, surface, pp, activity);
                                    log("resize: UpdateSurfaceGameWithPlatformParams finished");
                                }
                                if let Some(addr) = native_ptr("onSurfaceChangedNative") {
                                    let f: extern "C" fn(*mut c_void, usize, i64, usize, i32, i32, i32) =
                                        unsafe { std::mem::transmute(addr) };
                                    f(env, activity, ret, surface, 1, ww, hh);
                                }
                                if let Some(addr) = native_ptr("onSurfaceRedrawNeededNative") {
                                    let f: extern "C" fn(*mut c_void, usize, i64, usize) =
                                        unsafe { std::mem::transmute(addr) };
                                    f(env, activity, ret, surface);
                                }
                            }
                        }
                    }
                    if !dump_addrs.is_empty() && last_dump.elapsed().as_secs_f32() >= 1.5 {
                        last_dump = std::time::Instant::now();
                        let mut ds = String::new();
                        for (n, va) in &dump_addrs {
                            let p = (lib.bias as usize).wrapping_add(*va as usize) as *const u8;
                            let b = unsafe { std::slice::from_raw_parts(p, 4) };
                            ds.push_str(&format!("{n}={:02x}{:02x}{:02x}{:02x} ", b[0], b[1], b[2], b[3]));
                        }
                        log(&format!("flags@{}s {ds}", t0.elapsed().as_secs()));
                    }
                    {
                        static MEM_DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                        if *MEM_DEBUG.get_or_init(|| std::env::var_os("R4L_MEM_DEBUG").is_some()) {
                            static LAST_MEM: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);
                            let now = t0.elapsed().as_secs();
                            let mut lm = LAST_MEM.lock().unwrap();
                            let due = lm.map(|(t, _)| now >= t + 15).unwrap_or(true);
                            if due {
                                *lm = Some((now, 0));
                                let rss = std::fs::read_to_string("/proc/self/statm").ok()
                                    .and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()))
                                    .map(|pages| pages * 4 / 1024).unwrap_or(0);
                                let ns = strings().lock().unwrap().len();
                                let nc = classes().lock().unwrap().len();
                                let nm = methods().lock().unwrap().len();
                                let nf = fields().lock().unwrap().len();
                                let no = object_classes().lock().unwrap().len();
                                let na = arrays().lock().unwrap().len();
                                let nd = direct_buffers().lock().unwrap().len();
                                let nr = ref_counts().lock().unwrap().len();
                                let dl = DELETE_LOCAL_COUNT.load(Ordering::Relaxed);
                                let dg = DELETE_GLOBAL_COUNT.load(Ordering::Relaxed);
                                let pf = POP_FRAME_COUNT.load(Ordering::Relaxed);
                                let ng = NEW_GLOBAL_COUNT.load(Ordering::Relaxed);
                                let hs = HANDLE_SEQ.load(Ordering::Relaxed);
                                eprintln!("[r4l:mem] t={now}s rss={rss}Mo handles={hs} strings={ns} classes={nc} methods={nm} fields={nf} objs={no} arrays={na} dbuf={nd} refs={nr} delL={dl} delG={dg} popF={pf} newG={ng}");
                            }
                        }
                    }
                    static LOCK_DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                    let lock_dbg = *LOCK_DEBUG.get_or_init(|| std::env::var_os("R4L_INPUT_DEBUG").is_some());
                    {
                        let locked = lib
                            .export_addr("Java_com_roblox_engine_jni_NativeInputInterface_nativeGetMainWindowIsMouseLockedCenter")
                            .map(|a| {
                                let f: extern "C" fn() -> u8 = unsafe { std::mem::transmute(a) };
                                f() != 0
                            })
                            .unwrap_or(false);
                        static LAST_LOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                        let prev = LAST_LOCK.swap(locked, std::sync::atomic::Ordering::Relaxed);
                        if locked != prev && lock_dbg {
                            eprintln!("[r4l:in] mouse lock center = {locked}");
                        }
                        let mode: i32 = unsafe {
                            let get_eng: extern "C" fn(u32) -> *const u8 =
                                std::mem::transmute((lib.bias as usize).wrapping_add(0x200f5ba));
                            let ep = get_eng(4);
                            if ep.is_null() {
                                -1
                            } else {
                                let inp = *(ep.add(0x10a8) as *const *const u8);
                                if inp.is_null() { -1 } else { *(inp.add(0x88) as *const i32) }
                            }
                        };
                        if lock_dbg {
                            static LAST_MODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
                            if LAST_MODE.swap(mode, std::sync::atomic::Ordering::Relaxed) != mode {
                                eprintln!("[r4l:in] mouse mode = {mode}");
                            }
                        }
                        // mode 1 = LOCK_CENTER (1re personne), mode 2 = LOCK_IN_PLACE
                        // (clic droit 3e personne) : dans les deux cas on capture le
                        // pointeur et on emet des deltas relatifs.
                        unsafe { r4l_input_set_locked((mode != 0) as i32) };
                    }
                    let mut evs = [R4lInputEvent { type_: 0, i0: 0, i1: 0, i2: 0, i3: 0, f0: 0.0, f1: 0.0, f2: 0.0, f3: 0.0 }; 32];
                    let n = unsafe { r4l_input_poll(evs.as_mut_ptr(), evs.len() as i32) };
                    static IN_DBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                    let in_dbg = *IN_DBG.get_or_init(|| std::env::var_os("R4L_INPUT_DEBUG").is_some());
                    for e in &evs[..n.max(0) as usize] {
                        if in_dbg {
                            eprintln!("[r4l:in] input type={} i=({},{},{},{}) f=({:.1},{:.1},{:.1},{:.1})", e.type_, e.i0, e.i1, e.i2, e.i3, e.f0, e.f1, e.f2, e.f3);
                        }
                        let active_id = textbox().lock().unwrap().0;
                        match e.type_ {
                            1 => {
                                if active_id != 0 {
                                    // Champ texte actif : on gere nous-memes le clavier
                                    // (le texte imprimable vient de la file X11, traitee
                                    // apres la boucle d'evenements via syncTextboxText...).
                                    if e.i0 != 0 {
                                        match e.i2 {
                                            67 => { // BackSpace
                                                let mut tb = textbox().lock().unwrap();
                                                tb.1.pop();
                                                let txt = tb.1.clone();
                                                drop(tb);
                                                sync_text(&txt);
                                            }
                                            66 => { // Return / Entree : commit
                                                let txt = textbox().lock().unwrap().1.clone();
                                                // Sequence Java RbxKeyboard$b.onEditorAction :
                                                // k() (sync texte deja fait), puis
                                                // nativeReturnPressed, puis nativePassText(..., true).
                                                // Ne pas appeler nativeReleaseFocus ici : il annulait
                                                // l'envoi (chat/recherche) ; c'est nativePassText qui
                                                // provoque hideKeyboard cote Java.
                                                sync_text(&txt);
                                                if let Some(f) = return_f {
                                                    f(env, bridge_cls, active_id);
                                                }
                                                send_text(active_id, &txt, true);
                                                let mut tb = textbox().lock().unwrap();
                                                *tb = (0, String::new());
                                                drop(tb);
                                                text_overlay_hide();
                                            }
                                            111 => { // Escape : quitte le champ
                                                if let Some(f) = release_f {
                                                    f(env, bridge_cls, active_id);
                                                }
                                                let mut tb = textbox().lock().unwrap();
                                                *tb = (0, String::new());
                                                drop(tb);
                                                text_overlay_hide();
                                            }
                                            _ => {}
                                        }
                                    } else if let Some(f) = key_f {
                                        // Toujours transmettre les KeyRelease au
                                        // moteur, meme pendant la saisie : sinon une
                                        // touche de mouvement maintenue a l'ouverture
                                        // du clavier reste bloquee.
                                        f(env, bridge_cls, 0, e.i1, e.i2, 0);
                                    }
                                } else if let Some(f) = key_f {
                                    f(env, bridge_cls, e.i0 as u8, e.i1, e.i2, e.i3 as u8);
                                }
                            }
                            2 => {
                                if let Some(f) = move_f {
                                    f(env, input_cls, e.f0, e.f1, e.f2, e.f3);
                                }
                            }
                            3 => {
                                if let Some(f) = btn_f {
                                    f(env, input_cls, e.f0, e.f1, e.i0 as u8, e.i1);
                                }
                            }
                            4 => {
                                if let Some(f) = wheel_f {
                                    f(env, input_cls, e.f0, e.f1, e.f2);
                                }
                            }
                            _ => {}
                        }
                    }
                    // Collage (Ctrl+V / Ctrl+Shift+V / Shift+Insert) : lit le
                    // presse-papiers X11 (UTF-8) et l'ajoute au champ texte actif.
                    if unsafe { r4l_input_take_paste() } != 0 {
                        let id = textbox().lock().unwrap().0;
                        if id != 0 {
                            let mut cbuf = vec![0u8; 16384];
                            let cn = unsafe {
                                r4l_clipboard_get_text(cbuf.as_mut_ptr() as *mut c_char, cbuf.len() as i32)
                            };
                            if cn > 0 {
                                let raw = String::from_utf8_lossy(&cbuf[..cn as usize]);
                                // Les champs Roblox sont mono-ligne : retirer les
                                // sauts de ligne eventuels du presse-papiers.
                                let pasted: String = raw.chars().filter(|&c| c != '\r' && c != '\n').collect();
                                if !pasted.is_empty() {
                                    if std::env::var_os("R4L_TEXT_DEBUG").is_some() {
                                        log(&format!("X11 paste ({} bytes): {:?}", pasted.len(), pasted));
                                    }
                                    let mut tb = textbox().lock().unwrap();
                                    if tb.0 == id {
                                        tb.1.push_str(&pasted);
                                        let txt = tb.1.clone();
                                        drop(tb);
                                        sync_text(&txt);
                                    }
                                }
                            }
                        }
                    }
                    // Texte imprime au clavier (XLookupString -> Latin-1) : mise a
                    // jour en direct du champ actif via syncTextboxTextAndCursorPosition2,
                    // exactement comme RbxKeyboard.k() cote Android.
                    let mut tbuf = [0u8; 128];
                    let tn = unsafe { r4l_input_take_text(tbuf.as_mut_ptr() as *mut c_char, tbuf.len() as i32) };
                    if tn > 0 {
                        let id = textbox().lock().unwrap().0;
                        if id != 0 {
                            let typed: String = tbuf[..tn as usize].iter().map(|&b| b as char).collect();
                            if std::env::var_os("R4L_TEXT_DEBUG").is_some() {
                                log(&format!("X11 text received ({} bytes): {:?}", tn, typed));
                            }
                            let mut tb = textbox().lock().unwrap();
                            if tb.0 == id {
                                tb.1.push_str(&typed);
                                let txt = tb.1.clone();
                                drop(tb);
                                sync_text(&txt);
                            }
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(16));
                    if unsafe { r4l_window_closed() } != 0 {
                        log("window closed by user");
                        break;
                    }
                    if let Some(s) = hold_secs {
                        if s > 0 && t0.elapsed().as_secs() >= s as u64 {
                            break;
                        }
                    }
                }
                log("nativeCallMessagesFromMainThread pump finished");
                // Dernier export des cookies avant sortie propre.
                let _ = persist_engine_cookies(lib, env, &cookie_domains(), &default_cookie_path());
                // Sortie immediate : le demontage C++ de libroblox avec des threads
                // HTTP/rendu encore actifs provoque un SIGSEGV pendant l'arret.
                // On termine le processus proprement apres avoir vide les logs.
                use std::io::Write;
                let _ = std::io::stdout().flush();
                let _ = std::io::stderr().flush();
                // _exit (et non exit) : ne pas executer les destructeurs statiques
                // C++ de libroblox qui coupent les requetes HTTP et crashent.
                extern "C" { fn _exit(status: i32) -> !; }
                unsafe { _exit(0) }
            } else if let Some(secs) = hold_secs {
                extern "C" { fn sleep(s: u32) -> u32; }
                unsafe { sleep(secs); }
            }
        let _ = surface;
    }
    ret
}

extern "C" {
    fn r4l_audio_init(sample_rate: u32, channels: u32, bits: u32) -> i32;
    fn r4l_audio_write(data: *const u8, len: usize) -> i32;
    fn r4l_audio_close();
    fn r4l_input_set_locked(locked: i32);
}

fn audio_write(pcm: &[u8]) {
    let cfg = *AUDIO.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if let Some(c) = cfg {
        unsafe {
            r4l_audio_init(c.sample_rate, c.channels, c.bits);
            r4l_audio_write(pcm.as_ptr(), pcm.len());
        }
    }
}
fn audio_close() {
    *AUDIO.get_or_init(|| Mutex::new(None)).lock().unwrap() = None;
    unsafe { r4l_audio_close(); }
}

/// Charge `path`, execute les constructeurs, appelle `JNI_OnLoad`, puis
/// `Java_com_google_androidgamesdk_GameActivity_initializeNativeCode` (et
/// onStart/onResume) dans un processus fils avec des arguments simules.
pub fn run_activity_init(path: &Path) -> Result<ActivityOutcome, String> {
    let lib = crate::loader::LoadedLib::load(path)?;
    let onload = lib.export_addr("JNI_OnLoad").ok_or("JNI_OnLoad missing from exports")?;
    let init_name = "Java_com_google_androidgamesdk_GameActivity_initializeNativeCode";
    let init_addr = lib.export_addr(init_name).ok_or("initializeNativeCode missing from exports")?;
    let vm = vm_ptr();
    let _ = env_ptr();
    if std::env::var_os("R4L_JNI_NOFORK").is_some() {
        log("R4L_JNI_NOFORK mode: running in current process");
        let ret = activity_child(&lib, onload, init_addr, vm);
        return Ok(ActivityOutcome { signal: 0, ret, completed: true });
    }
    let mut fds = [-1i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return Err("pipe failed".into());
    }
    let pid = unsafe { fork() };
    if pid < 0 {
        unsafe { close(fds[0]); close(fds[1]); }
        return Err("fork failed".into());
    }
    if pid == 0 {
        unsafe { close(fds[0]); }
        let ret = activity_child(&lib, onload, init_addr, vm);
        let bytes = ret.to_ne_bytes();
        unsafe {
            let _ = write(fds[1], bytes.as_ptr() as *const c_void, bytes.len());
            close(fds[1]);
        }
        unsafe { _exit(0); }
    }
    unsafe { close(fds[1]); }
    let mut ret = 0i64;
    let mut got = 0usize;
    unsafe {
        let n = read(fds[0], &mut ret as *mut i64 as *mut c_void, 8);
        close(fds[0]);
        if n > 0 { got = n as usize; }
    }
    let mut status = 0i32;
    unsafe { waitpid(pid, &mut status, 0); }
    let sig = status & 0x7f;
    let code = (status >> 8) & 0xff;
    if sig != 0 {
        log(&format!("initializeNativeCode: child died with signal {sig}"));
        return Ok(ActivityOutcome { signal: sig, ret: 0, completed: false });
    }
    if got == 8 {
        log(&format!("initializeNativeCode returned {ret:#x}"));
        return Ok(ActivityOutcome { signal: 0, ret, completed: true });
    }
    log(&format!("initializeNativeCode: child exited early (exit {code})"));
    Ok(ActivityOutcome { signal: 0, ret: 0, completed: false })
}

#[repr(C)]
#[derive(Clone, Copy)]
struct R4lInputEvent {
    type_: i32,
    i0: i32,
    i1: i32,
    i2: i32,
    i3: i32,
    f0: f32,
    f1: f32,
    f2: f32,
    f3: f32,
}

extern "C" {
    fn r4l_input_poll(out: *mut R4lInputEvent, max: i32) -> i32;
    fn r4l_window_closed() -> i32;
    fn r4l_gfx_get_size(w: *mut i32, h: *mut i32);
    fn ALooper_pollOnce(timeout_ms: i32, out_fd: *mut i32, out_events: *mut i32, out_data: *mut *mut c_void) -> i32;
    fn r4l_input_take_text(out: *mut c_char, cap: i32) -> i32;
    fn r4l_input_take_paste() -> i32;
    fn r4l_clipboard_get_text(out: *mut c_char, cap: i32) -> i32;
    fn r4l_text_overlay_update(text: *const c_char);
    fn r4l_text_overlay_hide();
    fn r4l_text_overlay_set_rect(x: f32, y: f32, w: f32, h: f32, font_size: f32, color: u32);
}

/// Affiche le contenu du champ texte actif dans un petit bandeau X11
/// (equivalent de l'EditText Android superpose par le client officiel).
fn text_overlay_set(text: &str) {
    let clean: String = text.chars().filter(|&c| c != '\0').collect();
    if let Ok(cs) = CString::new(clean) {
        unsafe { r4l_text_overlay_update(cs.as_ptr()) };
    }
}

fn text_overlay_hide() {
    unsafe { r4l_text_overlay_hide() };
}
