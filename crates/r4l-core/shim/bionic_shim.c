/* Shim bionic minimal (M2) : implementations reelles des symboles Android
 * "hors rendu" importes par libroblox.so. Le rendu (EGL/GLES) et les API NDK
 * (AAsset, AMedia, ALooper...) restent des stubs generiques (M4/M5). */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <elf.h>
#include <errno.h>
#include <link.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <signal.h>
#include <unistd.h>
#include <wchar.h>
#include <time.h>

/* ------------------------------------------------------------------ log */

static int g_log_count = 0;
static const int g_log_limit = 2000;

static void r4l_log(int prio, const char *tag, const char *msg) {
    if (g_log_count >= g_log_limit) {
        return;
    }
    g_log_count++;
    if (g_log_count == g_log_limit) {
        fprintf(stderr, "[r4l:log] (limit of %d lines reached, rest suppressed)\n", g_log_limit);
        return;
    }
    static const char lv[] = "??VDIWEF";
    char c = (prio >= 0 && prio <= 7) ? lv[prio] : '?';
    fprintf(stderr, "[r4l:log/%c][%s] %s\n", c, tag ? tag : "-", msg ? msg : "");
}

int __android_log_write(int prio, const char *tag, const char *text) {
    r4l_log(prio, tag, text);
    return (int)strlen(text ? text : "");
}

int __android_log_buf_write(int bufid, int prio, const char *tag, const char *text) {
    (void)bufid;
    return __android_log_write(prio, tag, text);
}

int __android_log_print(int prio, const char *tag, const char *fmt, ...) {
    char buf[2048];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof buf, fmt ? fmt : "", ap);
    va_end(ap);
    r4l_log(prio, tag, buf);
    return (int)strlen(buf);
}

void __android_log_assert(const char *cond, const char *tag, const char *fmt, ...) {
    char buf[2048];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof buf, fmt ? fmt : "", ap);
    va_end(ap);
    fprintf(stderr, "[r4l:log/FATAL][%s] assertion '%s': %s\n", tag ? tag : "-", cond ? cond : "?", buf);
    abort();
}

void android_set_abort_message(const char *msg) {
    fprintf(stderr, "[r4l:abort_message] %s\n", msg ? msg : "(null)");
}

/* ------------------------------------------------------- system properties */

struct prop {
    const char *name;
    const char *value;
};

static const struct prop g_props[] = {
    {"ro.build.version.sdk", "33"},
    {"ro.build.version.release", "13"},
    {"ro.build.version.codename", "REL"},
    {"ro.build.type", "user"},
    {"ro.build.tags", "release-keys"},
    {"ro.build.fingerprint", "Roblox4Linux/r4l/r4l:13/TQ2A.230505.002/1:user/release-keys"},
    {"ro.product.model", "Roblox4Linux"},
    {"ro.product.manufacturer", "Roblox4Linux"},
    {"ro.product.brand", "r4l"},
    {"ro.product.name", "r4l"},
    {"ro.product.device", "r4l"},
    {"ro.product.board", "r4l"},
    {"ro.product.cpu.abi", "x86_64"},
    {"ro.product.cpu.abilist", "x86_64"},
    {"ro.product.cpu.abilist32", ""},
    {"ro.product.cpu.abilist64", "x86_64"},
    {"ro.hardware", "r4l"},
    {"ro.hardware.egl", "r4l"},
    {"ro.board.platform", "r4l"},
    {"ro.soc.model", "r4l"},
    {"ro.soc.manufacturer", "Roblox4Linux"},
    {"ro.debuggable", "0"},
    {"ro.secure", "1"},
    {"ro.kernel.qemu", "0"},
    {"ro.boot.qemu", "0"},
    {"ro.config.low_ram", "false"},
    {"ro.opengles.version", "196610"},
    {"ro.hardware.vulkan", "r4l"},
    {"persist.sys.timezone", "UTC"},
    {"ro.osversion", "r4l"},
    {"ro.characteristic.low_ram", "false"},
};

int __system_property_get(const char *name, char *value) {
    if (!name || !value) {
        return 0;
    }
    for (size_t i = 0; i < sizeof g_props / sizeof g_props[0]; i++) {
        if (strcmp(g_props[i].name, name) == 0) {
            size_t n = strlen(g_props[i].value);
            memcpy(value, g_props[i].value, n + 1);
            return (int)n;
        }
    }
    static int unknown_logged = 0;
    if (unknown_logged < 50) {
        unknown_logged++;
        fprintf(stderr, "[r4l:prop] unknown: %s\n", name);
    }
    value[0] = '\0';
    return 0;
}

/* --------------------------------------------- fortify / bionic helpers */

void __FD_CLR_chk(int fd, fd_set *set, size_t size) {
    (void)size;
    FD_CLR(fd, set);
}

int __FD_ISSET_chk(int fd, fd_set *set, size_t size) {
    (void)size;
    return FD_ISSET(fd, set);
}

void __FD_SET_chk(int fd, fd_set *set, size_t size) {
    (void)size;
    FD_SET(fd, set);
}

ssize_t __write_chk(int fd, const void *buf, size_t count, size_t buf_size) {
    (void)buf_size;
    return write(fd, buf, count);
}

/* Variante GNU de strerror_r (renvoie char*). Sur glibc avec _GNU_SOURCE,
 * strerror_r a deja cette signature. */
char *__gnu_strerror_r(int errnum, char *buf, size_t buflen) {
    return strerror_r(errnum, buf, buflen);
}

size_t r4l_fwrite(const void *ptr, size_t size, size_t count, FILE *stream);

/* ------------------------------------------------------------- AHardwareBuffer */

void AHardwareBuffer_acquire(void *buffer) { (void)buffer; }
void AHardwareBuffer_release(void *buffer) { (void)buffer; }

/* ------------------------------------------------------ bionic stdio bridge
 * bionic >= API 23 expose stdin/stdout/stderr comme des variables FILE* (comme
 * glibc), mais libroblox importe aussi l'ancien tableau __sF (3 x struct
 * __sFILE de 152 octets sur LP64). Un FILE* pointant dans __sF ne peut pas etre
 * passe tel quel a glibc (-> "invalid stdio handle"). On fournit donc un faux
 * __sF et on traduit les flux bionic vers les vrais flux glibc dans chaque
 * fonction stdio importee. */
unsigned char r4l_sF[3][152] __attribute__((aligned(8)));

static FILE *r4l_stream(FILE *fp) {
    uintptr_t p = (uintptr_t)fp;
    uintptr_t base = (uintptr_t)&r4l_sF[0][0];
    if (p >= base && p < base + 3u * 152u && ((p - base) % 152u) == 0) {
        unsigned idx = (unsigned)((p - base) / 152u);
        if (idx == 0) return stdin;
        if (idx == 1) return stdout;
        if (idx == 2) return stderr;
    }
    return fp;
}

int r4l_fflush(FILE *stream) { return fflush(r4l_stream(stream)); }
int r4l_fclose(FILE *stream) { return fclose(r4l_stream(stream)); }
void r4l_clearerr(FILE *stream) { clearerr(r4l_stream(stream)); }
int r4l_feof(FILE *stream) { return feof(r4l_stream(stream)); }
int r4l_ferror(FILE *stream) { return ferror(r4l_stream(stream)); }
int r4l_fileno(FILE *stream) { return fileno(r4l_stream(stream)); }
size_t r4l_fread(void *ptr, size_t size, size_t count, FILE *stream) {
    return fread(ptr, size, count, r4l_stream(stream));
}
size_t r4l___fread_chk(void *ptr, size_t size, size_t count, FILE *stream, size_t bos) {
    (void)bos;
    return fread(ptr, size, count, r4l_stream(stream));
}
size_t r4l_fwrite(const void *ptr, size_t size, size_t count, FILE *stream) {
    return fwrite(ptr, size, count, r4l_stream(stream));
}
int r4l_fprintf(FILE *stream, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfprintf(r4l_stream(stream), fmt, ap);
    va_end(ap);
    return r;
}
int r4l_vfprintf(FILE *stream, const char *fmt, va_list ap) {
    return vfprintf(r4l_stream(stream), fmt, ap);
}
int r4l_fscanf(FILE *stream, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfscanf(r4l_stream(stream), fmt, ap);
    va_end(ap);
    return r;
}
int r4l_fputc(int c, FILE *stream) { return fputc(c, r4l_stream(stream)); }
int r4l_fputs(const char *s, FILE *stream) { return fputs(s, r4l_stream(stream)); }
wint_t r4l_fputwc(wchar_t c, FILE *stream) { return fputwc(c, r4l_stream(stream)); }
char *r4l_fgets(char *buf, int size, FILE *stream) { return fgets(buf, size, r4l_stream(stream)); }
int r4l_getc(FILE *stream) { return getc(r4l_stream(stream)); }
int r4l_ungetc(int c, FILE *stream) { return ungetc(c, r4l_stream(stream)); }
int r4l_setvbuf(FILE *stream, char *buf, int mode, size_t size) {
    return setvbuf(r4l_stream(stream), buf, mode, size);
}
int r4l_fseek(FILE *stream, long off, int whence) { return fseek(r4l_stream(stream), off, whence); }
int r4l_fseeko(FILE *stream, off_t off, int whence) { return fseeko(r4l_stream(stream), off, whence); }
long r4l_ftell(FILE *stream) { return ftell(r4l_stream(stream)); }
off_t r4l_ftello(FILE *stream) { return ftello(r4l_stream(stream)); }

/* Symboles bionic specifiques (errno, fortify *_chk) */
int *__errno(void) { return &errno; }

char *__strchr_chk(const char *s, int c, size_t slen) {
    (void)slen;
    return strchr(s, c);
}

size_t __strlen_chk(const char *s, size_t bos) {
    (void)bos;
    return strlen(s);
}

char *__strncpy_chk2(char *dst, const char *src, size_t n, size_t dstlen, size_t srclen) {
    (void)dstlen;
    (void)srclen;
    return strncpy(dst, src, n);
}

size_t __fwrite_chk(const void *ptr, size_t size, size_t count, FILE *stream, size_t bos) {
    (void)bos;
    return r4l_fwrite(ptr, size, count, stream);
}

ssize_t __sendto_chk(int fd, const void *buf, size_t len, size_t buflen, int flags,
                     const void *addr, socklen_t addrlen) {
    (void)buflen;
    return sendto(fd, buf, len, flags, (const struct sockaddr *)addr, addrlen);
}

/* -------------------------------------------------- hooks zstd / gcov / JNI */

void ZSTD_trace_compress_begin(void) {}
void ZSTD_trace_compress_end(void) {}
void ZSTD_trace_decompress_begin(void) {}
void ZSTD_trace_decompress_end(void) {}
void __gcov_dump(void) {}
void __gcov_flush(void) {}

intptr_t Java_com_roblox_client_purchase_IAPPurchaseManager_nativeFinishPaymentsProtocolPurchaseWithReturn(
    void *env, void *thiz, void *a, void *b, void *c, void *d) {
    (void)env;
    (void)thiz;
    (void)a;
    (void)b;
    (void)c;
    (void)d;
    fprintf(stderr, "[r4l:shim] IAPPurchaseManager.nativeFinishPayments... called (stub -> 0)\n");
    return 0;
}

/* --------------------------------------------------- donnees libmediandk
 * AMEDIAFORMAT_KEY_* sont des variables `extern const char*` (pas des
 * fonctions) : le code fait GOT -> adresse de la variable -> pointeur chaine. */
const char *r4l_AMEDIAFORMAT_KEY_BIT_RATE = "bitrate";
const char *r4l_AMEDIAFORMAT_KEY_CHANNEL_COUNT = "channel-count";
const char *r4l_AMEDIAFORMAT_KEY_COLOR_FORMAT = "color-format";
const char *r4l_AMEDIAFORMAT_KEY_FRAME_RATE = "frame-rate";
const char *r4l_AMEDIAFORMAT_KEY_HEIGHT = "height";
const char *r4l_AMEDIAFORMAT_KEY_I_FRAME_INTERVAL = "i-frame-interval";
const char *r4l_AMEDIAFORMAT_KEY_MIME = "mime";
const char *r4l_AMEDIAFORMAT_KEY_SAMPLE_RATE = "sample-rate";
const char *r4l_AMEDIAFORMAT_KEY_STRIDE = "stride";
const char *r4l_AMEDIAFORMAT_KEY_WIDTH = "width";

/* Canari bionic (objet de donnees ; glibc n'exporte pas ce symbole). */
uintptr_t r4l_stack_chk_guard = 0x595e9fbd94fda766ULL;

/* ------------------------------------------------------------- sysconf
 * Les constantes _SC_* de bionic (Android) ne sont PAS celles de glibc :
 * par exemple bionic _SC_PAGESIZE=0x27 alors que glibc 39 vaut autre chose
 * (sysconf(39)==1000 sur glibc). On traduit donc chaque code bionic vers
 * le code glibc equivalent avant d'appeler le sysconf de l'hote.
 * Numeros bionic : bionic/libc/include/bits/sysconf.h. */
long r4l_sysconf(int name) {
    switch (name) {
#ifdef _SC_ARG_MAX
    case 0x0000: return sysconf(_SC_ARG_MAX);
#endif
#ifdef _SC_BC_BASE_MAX
    case 0x0001: return sysconf(_SC_BC_BASE_MAX);
#endif
#ifdef _SC_BC_DIM_MAX
    case 0x0002: return sysconf(_SC_BC_DIM_MAX);
#endif
#ifdef _SC_BC_SCALE_MAX
    case 0x0003: return sysconf(_SC_BC_SCALE_MAX);
#endif
#ifdef _SC_BC_STRING_MAX
    case 0x0004: return sysconf(_SC_BC_STRING_MAX);
#endif
#ifdef _SC_CHILD_MAX
    case 0x0005: return sysconf(_SC_CHILD_MAX);
#endif
#ifdef _SC_CLK_TCK
    case 0x0006: return sysconf(_SC_CLK_TCK);
#endif
#ifdef _SC_COLL_WEIGHTS_MAX
    case 0x0007: return sysconf(_SC_COLL_WEIGHTS_MAX);
#endif
#ifdef _SC_EXPR_NEST_MAX
    case 0x0008: return sysconf(_SC_EXPR_NEST_MAX);
#endif
#ifdef _SC_LINE_MAX
    case 0x0009: return sysconf(_SC_LINE_MAX);
#endif
#ifdef _SC_NGROUPS_MAX
    case 0x000a: return sysconf(_SC_NGROUPS_MAX);
#endif
#ifdef _SC_OPEN_MAX
    case 0x000b: return sysconf(_SC_OPEN_MAX);
#endif
    case 0x000c: return 128; /* _SC_PASS_MAX, absent de glibc */
#ifdef _SC_2_C_BIND
    case 0x000d: return sysconf(_SC_2_C_BIND);
#endif
#ifdef _SC_2_C_DEV
    case 0x000e: return sysconf(_SC_2_C_DEV);
#endif
#ifdef _SC_2_C_VERSION
    case 0x000f: return sysconf(_SC_2_C_VERSION);
#endif
#ifdef _SC_2_CHAR_TERM
    case 0x0010: return sysconf(_SC_2_CHAR_TERM);
#endif
#ifdef _SC_2_FORT_DEV
    case 0x0011: return sysconf(_SC_2_FORT_DEV);
#endif
#ifdef _SC_2_FORT_RUN
    case 0x0012: return sysconf(_SC_2_FORT_RUN);
#endif
#ifdef _SC_2_LOCALEDEF
    case 0x0013: return sysconf(_SC_2_LOCALEDEF);
#endif
#ifdef _SC_2_SW_DEV
    case 0x0014: return sysconf(_SC_2_SW_DEV);
#endif
#ifdef _SC_2_UPE
    case 0x0015: return sysconf(_SC_2_UPE);
#endif
#ifdef _SC_2_VERSION
    case 0x0016: return sysconf(_SC_2_VERSION);
#endif
#ifdef _SC_JOB_CONTROL
    case 0x0017: return sysconf(_SC_JOB_CONTROL);
#endif
#ifdef _SC_SAVED_IDS
    case 0x0018: return sysconf(_SC_SAVED_IDS);
#endif
#ifdef _SC_VERSION
    case 0x0019: return sysconf(_SC_VERSION);
#endif
#ifdef _SC_RE_DUP_MAX
    case 0x001a: return sysconf(_SC_RE_DUP_MAX);
#endif
#ifdef _SC_STREAM_MAX
    case 0x001b: return sysconf(_SC_STREAM_MAX);
#endif
#ifdef _SC_TZNAME_MAX
    case 0x001c: return sysconf(_SC_TZNAME_MAX);
#endif
#ifdef _SC_XOPEN_CRYPT
    case 0x001d: return sysconf(_SC_XOPEN_CRYPT);
#endif
#ifdef _SC_XOPEN_ENH_I18N
    case 0x001e: return sysconf(_SC_XOPEN_ENH_I18N);
#endif
#ifdef _SC_XOPEN_SHM
    case 0x001f: return sysconf(_SC_XOPEN_SHM);
#endif
#ifdef _SC_XOPEN_VERSION
    case 0x0020: return sysconf(_SC_XOPEN_VERSION);
#endif
#ifdef _SC_XOPEN_XCU_VERSION
    case 0x0021: return sysconf(_SC_XOPEN_XCU_VERSION);
#endif
#ifdef _SC_XOPEN_REALTIME
    case 0x0022: return sysconf(_SC_XOPEN_REALTIME);
#endif
#ifdef _SC_XOPEN_REALTIME_THREADS
    case 0x0023: return sysconf(_SC_XOPEN_REALTIME_THREADS);
#endif
#ifdef _SC_XOPEN_LEGACY
    case 0x0024: return sysconf(_SC_XOPEN_LEGACY);
#endif
#ifdef _SC_ATEXIT_MAX
    case 0x0025: return sysconf(_SC_ATEXIT_MAX);
#endif
#ifdef _SC_IOV_MAX
    case 0x0026: return sysconf(_SC_IOV_MAX);
#endif
#ifdef _SC_PAGESIZE
    case 0x0027: return sysconf(_SC_PAGESIZE);
    case 0x0028: return sysconf(_SC_PAGESIZE);
#endif
#ifdef _SC_XOPEN_UNIX
    case 0x0029: return sysconf(_SC_XOPEN_UNIX);
#endif
#ifdef _SC_XBS5_ILP32_OFF32
    case 0x002a: return sysconf(_SC_XBS5_ILP32_OFF32);
#endif
#ifdef _SC_XBS5_ILP32_OFFBIG
    case 0x002b: return sysconf(_SC_XBS5_ILP32_OFFBIG);
#endif
#ifdef _SC_XBS5_LP64_OFF64
    case 0x002c: return sysconf(_SC_XBS5_LP64_OFF64);
#endif
#ifdef _SC_XBS5_LPBIG_OFFBIG
    case 0x002d: return sysconf(_SC_XBS5_LPBIG_OFFBIG);
#endif
#ifdef _SC_AIO_LISTIO_MAX
    case 0x002e: return sysconf(_SC_AIO_LISTIO_MAX);
#endif
#ifdef _SC_AIO_MAX
    case 0x002f: return sysconf(_SC_AIO_MAX);
#endif
#ifdef _SC_AIO_PRIO_DELTA_MAX
    case 0x0030: return sysconf(_SC_AIO_PRIO_DELTA_MAX);
#endif
#ifdef _SC_DELAYTIMER_MAX
    case 0x0031: return sysconf(_SC_DELAYTIMER_MAX);
#endif
#ifdef _SC_MQ_OPEN_MAX
    case 0x0032: return sysconf(_SC_MQ_OPEN_MAX);
#endif
#ifdef _SC_MQ_PRIO_MAX
    case 0x0033: return sysconf(_SC_MQ_PRIO_MAX);
#endif
#ifdef _SC_RTSIG_MAX
    case 0x0034: return sysconf(_SC_RTSIG_MAX);
#endif
#ifdef _SC_SEM_NSEMS_MAX
    case 0x0035: return sysconf(_SC_SEM_NSEMS_MAX);
#endif
#ifdef _SC_SEM_VALUE_MAX
    case 0x0036: return sysconf(_SC_SEM_VALUE_MAX);
#endif
#ifdef _SC_SIGQUEUE_MAX
    case 0x0037: return sysconf(_SC_SIGQUEUE_MAX);
#endif
#ifdef _SC_TIMER_MAX
    case 0x0038: return sysconf(_SC_TIMER_MAX);
#endif
#ifdef _SC_ASYNCHRONOUS_IO
    case 0x0039: return sysconf(_SC_ASYNCHRONOUS_IO);
#endif
#ifdef _SC_FSYNC
    case 0x003a: return sysconf(_SC_FSYNC);
#endif
#ifdef _SC_MAPPED_FILES
    case 0x003b: return sysconf(_SC_MAPPED_FILES);
#endif
#ifdef _SC_MEMLOCK
    case 0x003c: return sysconf(_SC_MEMLOCK);
#endif
#ifdef _SC_MEMLOCK_RANGE
    case 0x003d: return sysconf(_SC_MEMLOCK_RANGE);
#endif
#ifdef _SC_MEMORY_PROTECTION
    case 0x003e: return sysconf(_SC_MEMORY_PROTECTION);
#endif
#ifdef _SC_MESSAGE_PASSING
    case 0x003f: return sysconf(_SC_MESSAGE_PASSING);
#endif
#ifdef _SC_PRIORITIZED_IO
    case 0x0040: return sysconf(_SC_PRIORITIZED_IO);
#endif
#ifdef _SC_PRIORITY_SCHEDULING
    case 0x0041: return sysconf(_SC_PRIORITY_SCHEDULING);
#endif
#ifdef _SC_REALTIME_SIGNALS
    case 0x0042: return sysconf(_SC_REALTIME_SIGNALS);
#endif
#ifdef _SC_SEMAPHORES
    case 0x0043: return sysconf(_SC_SEMAPHORES);
#endif
#ifdef _SC_SHARED_MEMORY_OBJECTS
    case 0x0044: return sysconf(_SC_SHARED_MEMORY_OBJECTS);
#endif
#ifdef _SC_SYNCHRONIZED_IO
    case 0x0045: return sysconf(_SC_SYNCHRONIZED_IO);
#endif
#ifdef _SC_TIMERS
    case 0x0046: return sysconf(_SC_TIMERS);
#endif
#ifdef _SC_GETGR_R_SIZE_MAX
    case 0x0047: return sysconf(_SC_GETGR_R_SIZE_MAX);
#endif
#ifdef _SC_GETPW_R_SIZE_MAX
    case 0x0048: return sysconf(_SC_GETPW_R_SIZE_MAX);
#endif
#ifdef _SC_LOGIN_NAME_MAX
    case 0x0049: return sysconf(_SC_LOGIN_NAME_MAX);
#endif
#ifdef _SC_THREAD_DESTRUCTOR_ITERATIONS
    case 0x004a: return sysconf(_SC_THREAD_DESTRUCTOR_ITERATIONS);
#endif
#ifdef _SC_THREAD_KEYS_MAX
    case 0x004b: return sysconf(_SC_THREAD_KEYS_MAX);
#endif
#ifdef _SC_THREAD_STACK_MIN
    case 0x004c: return sysconf(_SC_THREAD_STACK_MIN);
#endif
#ifdef _SC_THREAD_THREADS_MAX
    case 0x004d: return sysconf(_SC_THREAD_THREADS_MAX);
#endif
#ifdef _SC_TTY_NAME_MAX
    case 0x004e: return sysconf(_SC_TTY_NAME_MAX);
#endif
#ifdef _SC_THREADS
    case 0x004f: return sysconf(_SC_THREADS);
#endif
#ifdef _SC_THREAD_ATTR_STACKADDR
    case 0x0050: return sysconf(_SC_THREAD_ATTR_STACKADDR);
#endif
#ifdef _SC_THREAD_ATTR_STACKSIZE
    case 0x0051: return sysconf(_SC_THREAD_ATTR_STACKSIZE);
#endif
#ifdef _SC_THREAD_PRIORITY_SCHEDULING
    case 0x0052: return sysconf(_SC_THREAD_PRIORITY_SCHEDULING);
#endif
#ifdef _SC_THREAD_PRIO_INHERIT
    case 0x0053: return sysconf(_SC_THREAD_PRIO_INHERIT);
#endif
#ifdef _SC_THREAD_PRIO_PROTECT
    case 0x0054: return sysconf(_SC_THREAD_PRIO_PROTECT);
#endif
#ifdef _SC_THREAD_SAFE_FUNCTIONS
    case 0x0055: return sysconf(_SC_THREAD_SAFE_FUNCTIONS);
#endif
#ifdef _SC_NPROCESSORS_CONF
    case 0x0060: return sysconf(_SC_NPROCESSORS_CONF);
#endif
#ifdef _SC_NPROCESSORS_ONLN
    case 0x0061: return sysconf(_SC_NPROCESSORS_ONLN);
#endif
#ifdef _SC_PHYS_PAGES
    case 0x0062: return sysconf(_SC_PHYS_PAGES);
#endif
#ifdef _SC_AVPHYS_PAGES
    case 0x0063: return sysconf(_SC_AVPHYS_PAGES);
#endif
#ifdef _SC_MONOTONIC_CLOCK
    case 0x0064: return sysconf(_SC_MONOTONIC_CLOCK);
#endif
#ifdef _SC_2_PBS
    case 0x0065: return sysconf(_SC_2_PBS);
#endif
#ifdef _SC_2_PBS_ACCOUNTING
    case 0x0066: return sysconf(_SC_2_PBS_ACCOUNTING);
#endif
#ifdef _SC_2_PBS_CHECKPOINT
    case 0x0067: return sysconf(_SC_2_PBS_CHECKPOINT);
#endif
#ifdef _SC_2_PBS_LOCATE
    case 0x0068: return sysconf(_SC_2_PBS_LOCATE);
#endif
#ifdef _SC_2_PBS_MESSAGE
    case 0x0069: return sysconf(_SC_2_PBS_MESSAGE);
#endif
#ifdef _SC_2_PBS_TRACK
    case 0x006a: return sysconf(_SC_2_PBS_TRACK);
#endif
#ifdef _SC_ADVISORY_INFO
    case 0x006b: return sysconf(_SC_ADVISORY_INFO);
#endif
#ifdef _SC_BARRIERS
    case 0x006c: return sysconf(_SC_BARRIERS);
#endif
#ifdef _SC_CLOCK_SELECTION
    case 0x006d: return sysconf(_SC_CLOCK_SELECTION);
#endif
#ifdef _SC_CPUTIME
    case 0x006e: return sysconf(_SC_CPUTIME);
#endif
#ifdef _SC_HOST_NAME_MAX
    case 0x006f: return sysconf(_SC_HOST_NAME_MAX);
#endif
#ifdef _SC_IPV6
    case 0x0070: return sysconf(_SC_IPV6);
#endif
#ifdef _SC_RAW_SOCKETS
    case 0x0071: return sysconf(_SC_RAW_SOCKETS);
#endif
#ifdef _SC_READER_WRITER_LOCKS
    case 0x0072: return sysconf(_SC_READER_WRITER_LOCKS);
#endif
#ifdef _SC_REGEXP
    case 0x0073: return sysconf(_SC_REGEXP);
#endif
#ifdef _SC_SHELL
    case 0x0074: return sysconf(_SC_SHELL);
#endif
#ifdef _SC_SPAWN
    case 0x0075: return sysconf(_SC_SPAWN);
#endif
#ifdef _SC_SPIN_LOCKS
    case 0x0076: return sysconf(_SC_SPIN_LOCKS);
#endif
#ifdef _SC_SPORADIC_SERVER
    case 0x0077: return sysconf(_SC_SPORADIC_SERVER);
#endif
#ifdef _SC_SS_REPL_MAX
    case 0x0078: return sysconf(_SC_SS_REPL_MAX);
#endif
#ifdef _SC_SYMLOOP_MAX
    case 0x0079: return sysconf(_SC_SYMLOOP_MAX);
#endif
#ifdef _SC_THREAD_CPUTIME
    case 0x007a: return sysconf(_SC_THREAD_CPUTIME);
#endif
#ifdef _SC_THREAD_PROCESS_SHARED
    case 0x007b: return sysconf(_SC_THREAD_PROCESS_SHARED);
#endif
#ifdef _SC_THREAD_ROBUST_PRIO_INHERIT
    case 0x007c: return sysconf(_SC_THREAD_ROBUST_PRIO_INHERIT);
#endif
#ifdef _SC_THREAD_ROBUST_PRIO_PROTECT
    case 0x007d: return sysconf(_SC_THREAD_ROBUST_PRIO_PROTECT);
#endif
#ifdef _SC_THREAD_SPORADIC_SERVER
    case 0x007e: return sysconf(_SC_THREAD_SPORADIC_SERVER);
#endif
#ifdef _SC_TIMEOUTS
    case 0x007f: return sysconf(_SC_TIMEOUTS);
#endif
#ifdef _SC_TYPED_MEMORY_OBJECTS
    case 0x0088: return sysconf(_SC_TYPED_MEMORY_OBJECTS);
#endif
#ifdef _SC_V7_ILP32_OFF32
    case 0x0089: return sysconf(_SC_V7_ILP32_OFF32);
#endif
#ifdef _SC_V7_ILP32_OFFBIG
    case 0x008a: return sysconf(_SC_V7_ILP32_OFFBIG);
#endif
#ifdef _SC_V7_LP64_OFF64
    case 0x008b: return sysconf(_SC_V7_LP64_OFF64);
#endif
#ifdef _SC_V7_LPBIG_OFFBIG
    case 0x008c: return sysconf(_SC_V7_LPBIG_OFFBIG);
#endif
#ifdef _SC_LEVEL1_ICACHE_SIZE
    case 0x008f: return sysconf(_SC_LEVEL1_ICACHE_SIZE);
#endif
#ifdef _SC_LEVEL1_ICACHE_ASSOC
    case 0x0090: return sysconf(_SC_LEVEL1_ICACHE_ASSOC);
#endif
#ifdef _SC_LEVEL1_ICACHE_LINESIZE
    case 0x0091: return sysconf(_SC_LEVEL1_ICACHE_LINESIZE);
#endif
#ifdef _SC_LEVEL1_DCACHE_SIZE
    case 0x0092: return sysconf(_SC_LEVEL1_DCACHE_SIZE);
#endif
#ifdef _SC_LEVEL1_DCACHE_ASSOC
    case 0x0093: return sysconf(_SC_LEVEL1_DCACHE_ASSOC);
#endif
#ifdef _SC_LEVEL1_DCACHE_LINESIZE
    case 0x0094: return sysconf(_SC_LEVEL1_DCACHE_LINESIZE);
#endif
#ifdef _SC_LEVEL2_CACHE_SIZE
    case 0x0095: return sysconf(_SC_LEVEL2_CACHE_SIZE);
#endif
#ifdef _SC_LEVEL2_CACHE_ASSOC
    case 0x0096: return sysconf(_SC_LEVEL2_CACHE_ASSOC);
#endif
#ifdef _SC_LEVEL2_CACHE_LINESIZE
    case 0x0097: return sysconf(_SC_LEVEL2_CACHE_LINESIZE);
#endif
#ifdef _SC_LEVEL3_CACHE_SIZE
    case 0x0098: return sysconf(_SC_LEVEL3_CACHE_SIZE);
#endif
#ifdef _SC_LEVEL3_CACHE_ASSOC
    case 0x0099: return sysconf(_SC_LEVEL3_CACHE_ASSOC);
#endif
#ifdef _SC_LEVEL3_CACHE_LINESIZE
    case 0x009a: return sysconf(_SC_LEVEL3_CACHE_LINESIZE);
#endif
#ifdef _SC_LEVEL4_CACHE_SIZE
    case 0x009b: return sysconf(_SC_LEVEL4_CACHE_SIZE);
#endif
#ifdef _SC_LEVEL4_CACHE_ASSOC
    case 0x009c: return sysconf(_SC_LEVEL4_CACHE_ASSOC);
#endif
#ifdef _SC_LEVEL4_CACHE_LINESIZE
    case 0x009d: return sysconf(_SC_LEVEL4_CACHE_LINESIZE);
#endif
    case 0x009e: return 65; /* _SC_NSIG */
    default:
        errno = EINVAL;
        return -1;
    }
}

/* ================================ NDK ==================================== */
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <sys/stat.h>
#include <time.h>

/* ------------------------------ AAsset ----------------------------------- */

typedef struct r4l_asset {
    unsigned char *data;
    size_t len;
    size_t pos;
} r4l_asset;

static char *r4l_read_entire(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    long n = ftell(f);
    if (n < 0) { fclose(f); return NULL; }
    rewind(f);
    char *buf = (char *)malloc((size_t)n + 1);
    if (!buf) { fclose(f); return NULL; }
    size_t got = fread(buf, 1, (size_t)n, f);
    fclose(f);
    buf[got] = 0;
    *out_len = got;
    return buf;
}

static const char *r4l_asset_dirs(void) {
    const char *d = getenv("R4L_ASSET_DIRS");
    if (d && *d) return d;
    const char *root = getenv("R4L_ROOT");
    if (root && *root) {
        static char buf[4096];
        snprintf(buf, sizeof(buf), "%s/assets", root);
        return buf;
    }
    return "/tmp/r4l/assets";
}

void *AAssetManager_fromJava(void *env, void *mgr) {
    (void)env; (void)mgr;
    static int token;
    return &token;
}

void *AAssetManager_open(void *mgr, const char *filename, int mode) {
    (void)mgr; (void)mode;
    if (!filename) return NULL;
    const char *dirs = r4l_asset_dirs();
    char path[4096];
    const char *p = dirs;
    char *found = NULL;
    while (*p) {
        const char *end = strchr(p, ':');
        size_t n = end ? (size_t)(end - p) : strlen(p);
        if (n > 0 && n < sizeof path - 512) {
            const char *rel = filename;
            if (strncmp(rel, "assets/", 7) == 0) rel += 7;
            snprintf(path, sizeof path, "%.*s/%s", (int)n, p, filename);
            if (access(path, R_OK) == 0) { free(found); found = strdup(path); break; }
            snprintf(path, sizeof path, "%.*s/%s", (int)n, p, rel);
            if (access(path, R_OK) == 0) { free(found); found = strdup(path); break; }
        }
        if (!end) break;
        p = end + 1;
    }
    r4l_asset *a = (r4l_asset *)calloc(1, sizeof *a);
    if (!a) { free(found); return NULL; }
    if (found) {
        size_t n = 0;
        char *buf = r4l_read_entire(found, &n);
        if (!buf) { free(found); free(a); return NULL; }
        a->data = (unsigned char *)buf;
        a->len = n;
        fprintf(stderr, "[r4l:ndk] AAssetManager_open(\"%s\") -> %s (%zu o)\n", filename, found, n);
    } else {
        fprintf(stderr, "[r4l:ndk] AAssetManager_open(\"%s\") -> missing\n", filename);
    }
    free(found);
    return a;
}

int AAsset_read(void *asset, void *buf, size_t count) {
    r4l_asset *a = (r4l_asset *)asset;
    if (!a || !buf) return -1;
    size_t avail = a->len - a->pos;
    if (count > avail) count = avail;
    memcpy(buf, a->data + a->pos, count);
    a->pos += count;
    return (int)count;
}

int AAsset_seek(void *asset, off_t offset, int whence) {
    r4l_asset *a = (r4l_asset *)asset;
    if (!a) return -1;
    off_t base = whence == SEEK_SET ? 0 : whence == SEEK_CUR ? (off_t)a->pos : (off_t)a->len;
    off_t np = base + offset;
    if (np < 0) return -1;
    if ((size_t)np > a->len) np = (off_t)a->len;
    a->pos = (size_t)np;
    return (int)a->pos;
}

const void *AAsset_getBuffer(void *asset) {
    r4l_asset *a = (r4l_asset *)asset;
    return a ? (a->data ? (const void *)a->data : (const void *)"") : NULL;
}

off_t AAsset_getLength(void *asset) {
    r4l_asset *a = (r4l_asset *)asset;
    return a ? (off_t)a->len : 0;
}

off_t AAsset_getRemainingLength(void *asset) {
    r4l_asset *a = (r4l_asset *)asset;
    return a ? (off_t)(a->len - a->pos) : 0;
}

int AAsset_openFileDescriptor(void *asset, off_t *out_start, off_t *out_length) {
    (void)asset;
    if (out_start) *out_start = 0;
    if (out_length) *out_length = 0;
    return -1;
}

void AAsset_close(void *asset) {
    r4l_asset *a = (r4l_asset *)asset;
    if (!a) return;
    free(a->data);
    free(a);
}

/* ------------------------------ ALooper ---------------------------------- */

#define R4L_LOOPER_MAX_FDS 64

typedef struct r4l_looper_fd {
    int fd;
    int ident;
    int events;
    void *callback;
    void *data;
} r4l_looper_fd;

typedef struct r4l_looper {
    pthread_mutex_t lock;
    int refs;
    int wake_fd[2];
    r4l_looper_fd fds[R4L_LOOPER_MAX_FDS];
    int nfds;
} r4l_looper;

static __thread r4l_looper *tls_looper;

static r4l_looper *looper_alloc(void) {
    r4l_looper *l = (r4l_looper *)calloc(1, sizeof *l);
    if (!l) return NULL;
    pthread_mutex_init(&l->lock, NULL);
    l->refs = 1;
    if (pipe(l->wake_fd) == 0) {
        fcntl(l->wake_fd[0], F_SETFL, O_NONBLOCK);
        fcntl(l->wake_fd[1], F_SETFL, O_NONBLOCK);
    } else {
        l->wake_fd[0] = l->wake_fd[1] = -1;
    }
    return l;
}

void *ALooper_prepare(int opts) {
    (void)opts;
    if (!tls_looper) {
        tls_looper = looper_alloc();
        fprintf(stderr, "[r4l:ndk] ALooper_prepare() -> new looper %p\n", (void *)tls_looper);
    }
    return tls_looper;
}

void *ALooper_forThread(void) {
    /* Sur Android, le thread UI arrive avec un looper deja prepare par le
     * framework. On simule ce comportement en le creant paresseusement. */
    if (!tls_looper) {
        tls_looper = looper_alloc();
    }
    return tls_looper;
}

void ALooper_acquire(void *looper) {
    r4l_looper *l = (r4l_looper *)looper;
    if (!l) return;
    pthread_mutex_lock(&l->lock);
    l->refs++;
    pthread_mutex_unlock(&l->lock);
}

void ALooper_release(void *looper) {
    r4l_looper *l = (r4l_looper *)looper;
    if (!l) return;
    pthread_mutex_lock(&l->lock);
    l->refs--;
    int dead = l->refs <= 0;
    pthread_mutex_unlock(&l->lock);
    if (dead) {
        if (tls_looper == l) tls_looper = NULL;
        if (l->wake_fd[0] >= 0) close(l->wake_fd[0]);
        if (l->wake_fd[1] >= 0) close(l->wake_fd[1]);
        pthread_mutex_destroy(&l->lock);
        free(l);
    }
}

int ALooper_addFd(void *looper, int fd, int ident, int events, void *callback, void *data) {
    r4l_looper *l = (r4l_looper *)looper;
    if (!l) return -1;
    pthread_mutex_lock(&l->lock);
    if (l->nfds >= R4L_LOOPER_MAX_FDS) { pthread_mutex_unlock(&l->lock); return -1; }
    r4l_looper_fd *e = &l->fds[l->nfds++];
    e->fd = fd; e->ident = ident; e->events = events; e->callback = callback; e->data = data;
    pthread_mutex_unlock(&l->lock);
    fprintf(stderr, "[r4l:ndk] ALooper_addFd(fd=%d, ident=%d, events=0x%x, cb=%p)\n", fd, ident, events, callback);
    return l->nfds - 1;
}

int ALooper_removeFd(void *looper, int fd) {
    r4l_looper *l = (r4l_looper *)looper;
    if (!l) return -1;
    pthread_mutex_lock(&l->lock);
    for (int i = 0; i < l->nfds; i++) {
        if (l->fds[i].fd == fd) {
            l->fds[i] = l->fds[l->nfds - 1];
            l->nfds--;
            pthread_mutex_unlock(&l->lock);
            return 0;
        }
    }
    pthread_mutex_unlock(&l->lock);
    return -1;
}

static int looper_poll_locked(r4l_looper *l, int timeout_ms, int *out_fd, int *out_events, void **out_data, int *should_wake) {
    struct pollfd pfds[R4L_LOOPER_MAX_FDS + 1];
    int map[R4L_LOOPER_MAX_FDS];
    int n = 0;
    pthread_mutex_lock(&l->lock);
    if (l->wake_fd[0] >= 0) {
        pfds[n].fd = l->wake_fd[0];
        pfds[n].events = POLLIN;
        pfds[n].revents = 0;
        map[n] = -1;
        n++;
    }
    for (int i = 0; i < l->nfds; i++) {
        if (l->fds[i].fd < 0) continue;
        short ev = 0;
        if (l->fds[i].events & 1) ev |= POLLIN;
        if (l->fds[i].events & 2) ev |= POLLOUT;
        if (l->fds[i].events & 4) ev |= POLLERR;
        pfds[n].fd = l->fds[i].fd;
        pfds[n].events = ev;
        pfds[n].revents = 0;
        map[n] = i;
        n++;
    }
    pthread_mutex_unlock(&l->lock);
    if (n == 0) {
        if (timeout_ms < 0) return -3;
        struct timespec ts = { timeout_ms / 1000, (long)(timeout_ms % 1000) * 1000000L };
        nanosleep(&ts, NULL);
        return -3;
    }
    int r = poll(pfds, (nfds_t)n, timeout_ms);
    if (r < 0) {
        if (errno == EINTR) return -3;
        fprintf(stderr, "[r4l:ndk] ALooper_pollOnce: poll error %d\n", errno);
        return -4;
    }
    if (r == 0) return -3;
    for (int i = 0; i < n; i++) {
        if (!pfds[i].revents) continue;
        if (map[i] == -1) {
            char tmp[64];
            while (read(l->wake_fd[0], tmp, sizeof tmp) > 0) {}
            *should_wake = 1;
            return -1;
        }
        r4l_looper_fd e;
        pthread_mutex_lock(&l->lock);
        e = l->fds[map[i]];
        pthread_mutex_unlock(&l->lock);
        int ev = 0;
        if (pfds[i].revents & POLLIN) ev |= 1;
        if (pfds[i].revents & POLLOUT) ev |= 4;
        if (pfds[i].revents & (POLLERR | POLLHUP | POLLNVAL)) ev |= 8;
        if (out_fd) *out_fd = e.fd;
        if (out_events) *out_events = ev;
        if (out_data) *out_data = e.data;
        if (e.callback) {
            int (*cb)(int, int, void *) = (int (*)(int, int, void *))e.callback;
            int r2;
            pthread_mutex_unlock(&l->lock);
            r2 = cb(e.fd, ev, e.data);
            if (should_wake) *should_wake = (r2 != 0);
            return -2;
        }
        return e.ident;
    }
    return -3;
}

int ALooper_pollOnce(int timeout_ms, int *out_fd, int *out_events, void **out_data) {
    r4l_looper *l = (r4l_looper *)ALooper_prepare(0);
    if (!l) return -4;
    int should_wake = 0;
    int r = looper_poll_locked(l, timeout_ms, out_fd, out_events, out_data, &should_wake);
    return r;
}

int ALooper_pollAll(int timeout_ms, int *out_fd, int *out_events, void **out_data) {
    for (;;) {
        r4l_looper *l = (r4l_looper *)ALooper_prepare(0);
        if (!l) return -4;
        int r = looper_poll_locked(l, timeout_ms, out_fd, out_events, out_data, NULL);
        if (r != -2) return r;
    }
}

void ALooper_wake(void *looper) {
    r4l_looper *l = (r4l_looper *)looper;
    if (l && l->wake_fd[1] >= 0) {
        char c = 1;
        ssize_t ignored = write(l->wake_fd[1], &c, 1);
        (void)ignored;
    }
}

/* --------------------------- AConfiguration ------------------------------ */

typedef struct r4l_config {
    int language[2];
    int country[2];
    int orientation;
    int touchscreen;
    int density;
    int keyboard;
    int navigation;
    int input_flags;
    int gram_flags;
    int screen_size;
    int screen_long;
    int screen_layout;
    int ui_mode;
    int smallest_width_dp;
    int width_dp;
    int height_dp;
    int sdk_version;
    int screen_width_px;
    int screen_height_px;
    int nav_hidden;
    int color_mode;
    int gram;
} r4l_config;

static void r4l_config_defaults(r4l_config *c) {
    memset(c, 0, sizeof *c);
    c->language[0] = 'e'; c->language[1] = 'n';
    c->country[0] = 'U'; c->country[1] = 'S';
    c->orientation = 2;       /* landscape */
    c->touchscreen = 3;       /* finger */
    c->density = 320;
    c->keyboard = 1;          /* nokeys */
    c->navigation = 1;        /* nonav */
    c->screen_size = 2;       /* normal */
    c->screen_long = 1;       /* long */
    c->screen_layout = 1;     /* any */
    c->ui_mode = 1;           /* normal */
    c->smallest_width_dp = 720;
    c->width_dp = 1280;
    c->height_dp = 720;
    c->sdk_version = 33;
    c->screen_width_px = 1280;
    c->screen_height_px = 720;
    c->nav_hidden = 1;
    c->color_mode = 2;
}

void *AConfiguration_new(void) {
    r4l_config *c = (r4l_config *)malloc(sizeof *c);
    if (c) r4l_config_defaults(c);
    return c;
}

void AConfiguration_delete(void *config) { free(config); }

void AConfiguration_fromAssetManager(void *config, void *am) {
    (void)am;
    if (config) r4l_config_defaults((r4l_config *)config);
    fprintf(stderr, "[r4l:ndk] AConfiguration_fromAssetManager -> defaults 1280x720\n");
}

void AConfiguration_copy(void *dst, void *src) {
    if (dst && src) memcpy(dst, src, sizeof(r4l_config));
}

int AConfiguration_getLanguage(void *config, char *out) {
    r4l_config *c = (r4l_config *)config;
    if (!c || !out) return -1;
    out[0] = (char)c->language[0]; out[1] = (char)c->language[1];
    return 0;
}
int AConfiguration_getCountry(void *config, char *out) {
    r4l_config *c = (r4l_config *)config;
    if (!c || !out) return -1;
    out[0] = (char)c->country[0]; out[1] = (char)c->country[1];
    return 0;
}
#define R4L_CFG_GET(name, field) \
    int AConfiguration_get##name(void *config) { \
        r4l_config *c = (r4l_config *)config; \
        return c ? c->field : 0; \
    }
R4L_CFG_GET(Orientation, orientation)
R4L_CFG_GET(Touchscreen, touchscreen)
R4L_CFG_GET(Density, density)
R4L_CFG_GET(Keyboard, keyboard)
R4L_CFG_GET(Navigation, navigation)
R4L_CFG_GET(InputFlags, input_flags)
R4L_CFG_GET(ScreenSize, screen_size)
R4L_CFG_GET(ScreenLong, screen_long)
R4L_CFG_GET(ScreenLayout, screen_layout)
R4L_CFG_GET(UiMode, ui_mode)
R4L_CFG_GET(SmallestScreenWidthDp, smallest_width_dp)
R4L_CFG_GET(ScreenWidthDp, width_dp)
R4L_CFG_GET(ScreenHeightDp, height_dp)
R4L_CFG_GET(SdkVersion, sdk_version)
R4L_CFG_GET(NavHidden, nav_hidden)
R4L_CFG_GET(ColorMode, color_mode)
#define R4L_CFG_SET(name, field) \
    int AConfiguration_set##name(void *config, int v) { \
        r4l_config *c = (r4l_config *)config; \
        if (c) c->field = v; \
        return 0; \
    }
R4L_CFG_SET(Orientation, orientation)
R4L_CFG_SET(Touchscreen, touchscreen)
R4L_CFG_SET(Density, density)
R4L_CFG_SET(Keyboard, keyboard)
R4L_CFG_SET(Navigation, navigation)
R4L_CFG_SET(ScreenSize, screen_size)
R4L_CFG_SET(ScreenLong, screen_long)
R4L_CFG_SET(UiMode, ui_mode)
R4L_CFG_SET(SmallestScreenWidthDp, smallest_width_dp)
R4L_CFG_SET(ScreenWidthDp, width_dp)
R4L_CFG_SET(ScreenHeightDp, height_dp)
R4L_CFG_SET(SdkVersion, sdk_version)
R4L_CFG_SET(NavHidden, nav_hidden)
int AConfiguration_setLanguage(void *config, const char *v) {
    r4l_config *c = (r4l_config *)config;
    if (c && v) { c->language[0] = v[0]; c->language[1] = v[1] ? v[1] : 0; }
    return 0;
}
int AConfiguration_setCountry(void *config, const char *v) {
    r4l_config *c = (r4l_config *)config;
    if (c && v) { c->country[0] = v[0]; c->country[1] = v[1] ? v[1] : 0; }
    return 0;
}
int AConfiguration_diff(void *a, void *b) { (void)a; (void)b; return 0; }
int AConfiguration_match(void *a, void *b) { (void)a; (void)b; return 1; }
int AConfiguration_dump(void *a) { (void)a; return 0; }
int AConfiguration_hasConfigChanged(void *a) { (void)a; return 0; }

/* --------------------------- ANativeWindow ------------------------------- */

typedef struct r4l_window {
    int refs;
    int width;
    int height;
    int format;
} r4l_window;

static r4l_window g_default_window = { 1, 1280, 720, 1 };

void ANativeWindow_acquire(void *window) {
    r4l_window *w = (r4l_window *)window;
    if (w) w->refs++;
}

void ANativeWindow_release(void *window) {
    r4l_window *w = (r4l_window *)window;
    if (w) w->refs--;
    /* le window par defaut est statique : jamais libere */
}

void *ANativeWindow_fromSurface(void *env, void *surface) {
    (void)env; (void)surface;
    g_default_window.refs++;
    fprintf(stderr, "[r4l:ndk] ANativeWindow_fromSurface -> %p (1280x720)\n", (void *)&g_default_window);
    return &g_default_window;
}

extern int r4l_host_win_w;
extern int r4l_host_win_h;

static int ndk_verbose(void) {
    static int v = -1;
    if (v < 0) { const char *e = getenv("R4L_GFX_DEBUG"); v = (e && *e && *e != '0') ? 1 : 0; }
    return v;
}
int ANativeWindow_getWidth(void *window) {
    r4l_window *w = (r4l_window *)window;
    if (w == &g_default_window && r4l_host_win_w > 0) {
        static int last = -1;
        if (ndk_verbose() && last != r4l_host_win_w) { fprintf(stderr, "[r4l:ndk] ANativeWindow_getWidth -> %d (caller=%p)\n", r4l_host_win_w, __builtin_return_address(0)); last = r4l_host_win_w; }
        return r4l_host_win_w;
    }
    return w ? w->width : 1280;
}

int ANativeWindow_getHeight(void *window) {
    r4l_window *w = (r4l_window *)window;
    if (w == &g_default_window && r4l_host_win_h > 0) {
        static int last = -1;
        if (ndk_verbose() && last != r4l_host_win_h) { fprintf(stderr, "[r4l:ndk] ANativeWindow_getHeight -> %d\n", r4l_host_win_h); last = r4l_host_win_h; }
        return r4l_host_win_h;
    }
    return w ? w->height : 720;
}

int ANativeWindow_getFormat(void *window) {
    r4l_window *w = (r4l_window *)window;
    return w ? w->format : 1;
}

int ANativeWindow_setBuffersGeometry(void *window, int width, int height, int format) {
    r4l_window *w = (r4l_window *)window;
    if (!w) return -1;
    if (width > 0) w->width = width;
    if (height > 0) w->height = height;
    w->format = format;
    return 0;
}

/* ---------------------- pthread_attr_t (layout bionic) ------------------- */

typedef struct r4l_pthread_attr {
    uint32_t flags;
    uint32_t __pad;
    void *stack_base;
    size_t stack_size;
    size_t guard_size;
    int32_t sched_policy;
    int32_t sched_priority;
    char __reserved[16];
} r4l_pthread_attr;

#define R4L_PTHREAD_ATTR_FLAG_DETACHED 0x1u

int r4l_pthread_attr_init(void *attr) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    memset(a, 0, sizeof *a);
    return 0;
}
int r4l_pthread_attr_destroy(void *attr) { (void)attr; return 0; }
int r4l_pthread_attr_setdetachstate(void *attr, int state) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    if (state != 0 && state != 1) return 22;
    if (state == 1) a->flags |= R4L_PTHREAD_ATTR_FLAG_DETACHED;
    else a->flags &= ~R4L_PTHREAD_ATTR_FLAG_DETACHED;
    return 0;
}
int r4l_pthread_attr_getdetachstate(const void *attr, int *state) {
    const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
    if (!a || !state) return 22;
    *state = (a->flags & R4L_PTHREAD_ATTR_FLAG_DETACHED) ? 1 : 0;
    return 0;
}
int r4l_pthread_attr_setstacksize(void *attr, size_t size) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    if (size < 16384) return 22;
    a->stack_size = size;
    return 0;
}
int r4l_pthread_attr_getstacksize(const void *attr, size_t *size) {
    const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
    if (!a || !size) return 22;
    *size = a->stack_size;
    return 0;
}
int r4l_pthread_attr_setstack(void *attr, void *base, size_t size) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    a->stack_base = base;
    a->stack_size = size;
    return 0;
}
int r4l_pthread_attr_getstack(const void *attr, void **base, size_t *size) {
    const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
    if (!a) return 22;
    if (base) *base = a->stack_base;
    if (size) *size = a->stack_size;
    return 0;
}
int r4l_pthread_attr_setguardsize(void *attr, size_t size) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    a->guard_size = size;
    return 0;
}
int r4l_pthread_attr_getguardsize(const void *attr, size_t *size) {
    const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
    if (!a || !size) return 22;
    *size = a->guard_size;
    return 0;
}
int r4l_pthread_attr_setschedparam(void *attr, const struct sched_param *param) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a || !param) return 22;
    a->sched_priority = param->sched_priority;
    return 0;
}
int r4l_pthread_attr_getschedparam(const void *attr, struct sched_param *param) {
    const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
    if (!a || !param) return 22;
    param->sched_priority = a->sched_priority;
    return 0;
}
int r4l_pthread_attr_setinheritsched(void *attr, int inherit) {
    (void)attr;
    return inherit == 0 || inherit == 1 ? 0 : 22;
}
int r4l_pthread_attr_setschedpolicy(void *attr, int policy) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    a->sched_policy = policy;
    return 0;
}

#include <sched.h>
int r4l_pthread_create(unsigned long *thread, const void *attr, void *(*start)(void *), void *arg) {
    pthread_attr_t ga;
    pthread_attr_t *g = NULL;
    if (attr) {
        const r4l_pthread_attr *a = (const r4l_pthread_attr *)attr;
        pthread_attr_init(&ga);
        g = &ga;
        if (a->flags & R4L_PTHREAD_ATTR_FLAG_DETACHED) pthread_attr_setdetachstate(&ga, PTHREAD_CREATE_DETACHED);
        if (a->stack_size > 0) pthread_attr_setstacksize(&ga, a->stack_size);
        if (a->guard_size > 0) pthread_attr_setguardsize(&ga, a->guard_size);
        if (a->stack_base) pthread_attr_setstack(&ga, a->stack_base, a->stack_size);
        struct sched_param sp;
        memset(&sp, 0, sizeof sp);
        sp.sched_priority = a->sched_priority;
        pthread_attr_setschedparam(&ga, &sp);
        if (a->sched_policy != 0) pthread_attr_setschedpolicy(&ga, a->sched_policy);
    }
    int r = pthread_create((pthread_t *)thread, g, start, arg);
    fprintf(stderr, "[r4l:pthread] create start=%p arg=%p attr=%p stack=%zu -> r=%d tid=%lx\n",
            (void *)start, arg, attr, attr ? ((const r4l_pthread_attr *)attr)->stack_size : 0, r, r == 0 ? *thread : 0);
    if (g) pthread_attr_destroy(&ga);
    return r;
}

int r4l_pthread_getattr_np(unsigned long thread, void *attr) {
    r4l_pthread_attr *a = (r4l_pthread_attr *)attr;
    if (!a) return 22;
    memset(a, 0, sizeof *a);
    pthread_attr_t ga;
    if (pthread_getattr_np((pthread_t)thread, &ga) != 0) return 22;
    int detach = PTHREAD_CREATE_JOINABLE;
    pthread_attr_getdetachstate(&ga, &detach);
    if (detach == PTHREAD_CREATE_DETACHED) a->flags |= R4L_PTHREAD_ATTR_FLAG_DETACHED;
    void *base = NULL;
    size_t size = 0;
    pthread_attr_getstack(&ga, &base, &size);
    a->stack_base = base;
    a->stack_size = size;
    size_t guard = 0;
    pthread_attr_getguardsize(&ga, &guard);
    a->guard_size = guard;
    struct sched_param sp;
    memset(&sp, 0, sizeof sp);
    pthread_attr_getschedparam(&ga, &sp);
    a->sched_priority = sp.sched_priority;
    int policy = 0;
    pthread_attr_getschedpolicy(&ga, &policy);
    a->sched_policy = policy;
    pthread_attr_destroy(&ga);
    fprintf(stderr, "[r4l:pthread] getattr_np -> base=%p size=%zu\n", base, size);
    return 0;
}


/* ------------------------------------------------------------------
 * dl_iterate_phdr : l'unwindeur C++ embarque de libroblox (LLVM libunwind)
 * cherche les FDE via dl_iterate_phdr@plt. Comme libroblox est mappe
 * manuellement (pas par ld.so), glibc ne le voit pas -> l'unwind part en
 * recursion sur la pile de garde. On enveloppe l'appel reel et on ajoute
 * une entree synthetique decrivant libroblox (base + table des phdrs).
 * ------------------------------------------------------------------ */

static uintptr_t g_r4l_main_base = 0;

/* Stub generique des symboles non implementes : trace unique par site
 * d'appel (offset dans libroblox) puis retourne -1. */
long r4l_generic_stub_c(void) {
    static uintptr_t seen[128];
    static int nseen = 0;
    uintptr_t ra = (uintptr_t)__builtin_return_address(0);
    uintptr_t key = (g_r4l_main_base && ra > g_r4l_main_base) ? ra - g_r4l_main_base : ra;
    for (int i = 0; i < nseen; i++) if (seen[i] == key) return 0;
    if (nseen < 128) {
        seen[nseen++] = key;
        fprintf(stderr, "[r4l:jni] unimplemented JNI call from libroblox+0x%lx\n", (unsigned long)key);
        fflush(stderr);
    }
    return 0;
}

long r4l_missing_stub_c(void) {
    static uintptr_t seen[512];
    static int nseen = 0;
    uintptr_t ra = (uintptr_t)__builtin_return_address(0);
    uintptr_t key = (g_r4l_main_base && ra > g_r4l_main_base) ? ra - g_r4l_main_base : ra;
    for (int i = 0; i < nseen; i++) {
        if (seen[i] == key) return -1;
    }
    if (nseen < 512) {
        seen[nseen++] = key;
        fprintf(stderr, "[r4l:stub] unimplemented call from libroblox+0x%lx\n", (unsigned long)key);
        fflush(stderr);
    }
    return -1;
}

uintptr_t r4l_get_main_base(void) { return g_r4l_main_base; }

void r4l_set_main_base(uintptr_t base) {
    g_r4l_main_base = base;
}

int r4l_dl_iterate_phdr(int (*cb)(struct dl_phdr_info *, size_t, void *), void *data) {
    static int (*real_iter)(int (*)(struct dl_phdr_info *, size_t, void *), void *) = NULL;
    if (!real_iter) {
        void *h = dlopen("libc.so.6", RTLD_LAZY | RTLD_NOLOAD);
        if (!h) {
            h = dlopen("libc.so.6", RTLD_LAZY);
        }
        if (h) {
            real_iter = (int (*)(int (*)(struct dl_phdr_info *, size_t, void *), void *))dlsym(h, "dl_iterate_phdr");
        }
    }
    if (real_iter) {
        int r = real_iter(cb, data);
        if (r != 0) {
            return r;
        }
    }
    if (g_r4l_main_base != 0) {
        const Elf64_Ehdr *eh = (const Elf64_Ehdr *)g_r4l_main_base;
        if (eh->e_phnum > 0 && eh->e_phoff != 0) {
            struct dl_phdr_info info;
            memset(&info, 0, sizeof(info));
            info.dlpi_addr = (Elf64_Addr)g_r4l_main_base;
            info.dlpi_name = "libroblox.so";
            info.dlpi_phdr = (const Elf64_Phdr *)(g_r4l_main_base + eh->e_phoff);
            info.dlpi_phnum = eh->e_phnum;
            int r = cb(&info, sizeof(info), data);
            if (r != 0) {
                return r;
            }
        }
    }
    return 0;
}

/* --------------------------------------------------------- diagnostic reseau */
#include <arpa/inet.h>
#include <netdb.h>

static int r4l_net_debug(void) {
    static int v = -1;
    if (v < 0) {
        const char *s = getenv("R4L_NET_DEBUG");
        v = (s && *s && *s != '0') ? 1 : 0;
    }
    return v;
}

/* Bionic et glibc n'ont pas le meme ordre dans struct addrinfo :
 * bionic : ... ai_addrlen, ai_canonname, ai_addr, ai_next
 * glibc  : ... ai_addrlen, ai_addr, ai_canonname, ai_next
 * Le moteur (compile NDK) lit ai_addr a l'offset 0x20 (bionic). Sans
 * traduction il voyait NULL et renvoyait HttpError: DnsResolve. */
typedef struct r4l_addrinfo {
    int ai_flags;
    int ai_family;
    int ai_socktype;
    int ai_protocol;
    socklen_t ai_addrlen;
    char *ai_canonname;
    struct sockaddr *ai_addr;
    struct r4l_addrinfo *ai_next;
} r4l_addrinfo;

static void (*g_real_freeaddrinfo)(struct addrinfo *);
void r4l_freeaddrinfo(struct addrinfo *res);

static void (*real_freeaddrinfo_fn(void))(struct addrinfo *) {
    if (!g_real_freeaddrinfo) {
        void *h = dlopen("libc.so.6", RTLD_LAZY | RTLD_NOLOAD);
        if (!h) h = dlopen("libc.so.6", RTLD_LAZY);
        g_real_freeaddrinfo = (void (*)(struct addrinfo *))dlsym(h ? h : RTLD_NEXT, "freeaddrinfo");
    }
    return g_real_freeaddrinfo;
}

int r4l_getaddrinfo(const char *node, const char *service, const struct addrinfo *hints, struct addrinfo **res) {
    static int (*real_fn)(const char *, const char *, const struct addrinfo *, struct addrinfo **) = NULL;
    if (!real_fn) {
        void *h = dlopen("libc.so.6", RTLD_LAZY | RTLD_NOLOAD);
        if (!h) h = dlopen("libc.so.6", RTLD_LAZY);
        real_fn = (int (*)(const char *, const char *, const struct addrinfo *, struct addrinfo **))dlsym(h ? h : RTLD_NEXT, "getaddrinfo");
    }
    struct timespec ts0;
    clock_gettime(CLOCK_REALTIME, &ts0);
    struct addrinfo *tmp = NULL;
    int r = real_fn(node, service, hints, &tmp);
    if (r4l_net_debug()) {
        void *ra = __builtin_return_address(0);
        unsigned long base = r4l_get_main_base();
        fprintf(stderr, "[r4l:net %ld.%03ld] getaddrinfo(node=%s, service=%s, flags=%d family=%d) -> %d (%s) caller_off=%#lx\n",
                (long)ts0.tv_sec, ts0.tv_nsec / 1000000L,
                node ? node : "(null)", service ? service : "(null)",
                hints ? hints->ai_flags : -1, hints ? hints->ai_family : -1,
                r, gai_strerror(r), base ? (unsigned long)ra - base : 0UL);
    }
    if (r != 0) {
        if (res) *res = NULL;
        return r;
    }
    r4l_addrinfo *head = NULL, **tail = &head;
    for (struct addrinfo *ai = tmp; ai; ai = ai->ai_next) {
        r4l_addrinfo *n = (r4l_addrinfo *)calloc(1, sizeof(*n));
        if (!n) {
            real_freeaddrinfo_fn()(tmp);
            r4l_freeaddrinfo((struct addrinfo *)head);
            if (res) *res = NULL;
            return EAI_MEMORY;
        }
        n->ai_flags = ai->ai_flags;
        n->ai_family = ai->ai_family;
        n->ai_socktype = ai->ai_socktype;
        n->ai_protocol = ai->ai_protocol;
        n->ai_addrlen = ai->ai_addrlen;
        if (ai->ai_addr && ai->ai_addrlen) {
            n->ai_addr = (struct sockaddr *)malloc(ai->ai_addrlen);
            if (!n->ai_addr) {
                free(n);
                real_freeaddrinfo_fn()(tmp);
                r4l_freeaddrinfo((struct addrinfo *)head);
                if (res) *res = NULL;
                return EAI_MEMORY;
            }
            memcpy(n->ai_addr, ai->ai_addr, ai->ai_addrlen);
        }
        if (ai->ai_canonname) {
            size_t l = strlen(ai->ai_canonname) + 1;
            n->ai_canonname = (char *)malloc(l);
            if (!n->ai_canonname) {
                free(n->ai_addr);
                free(n);
                real_freeaddrinfo_fn()(tmp);
                r4l_freeaddrinfo((struct addrinfo *)head);
                if (res) *res = NULL;
                return EAI_MEMORY;
            }
            memcpy(n->ai_canonname, ai->ai_canonname, l);
        }
        n->ai_next = NULL;
        *tail = n;
        tail = &n->ai_next;
        if (r4l_net_debug() && ai == tmp) {
            char buf[INET6_ADDRSTRLEN] = "?";
            void *a = NULL;
            if (ai->ai_family == AF_INET && ai->ai_addr) a = &((struct sockaddr_in *)ai->ai_addr)->sin_addr;
            else if (ai->ai_family == AF_INET6 && ai->ai_addr) a = &((struct sockaddr_in6 *)ai->ai_addr)->sin6_addr;
            if (a) inet_ntop(ai->ai_family, a, buf, sizeof buf);
            fprintf(stderr, "[r4l:net]   first result family=%d socktype=%d addr=%s\n",
                    ai->ai_family, ai->ai_socktype, buf);
        }
    }
    real_freeaddrinfo_fn()(tmp);
    if (res) *res = (struct addrinfo *)head;
    return 0;
}

void r4l_freeaddrinfo(struct addrinfo *res) {
    r4l_addrinfo *p = (r4l_addrinfo *)res;
    while (p) {
        r4l_addrinfo *n = p->ai_next;
        free(p->ai_addr);
        free(p->ai_canonname);
        free(p);
        p = n;
    }
}

struct hostent *r4l_gethostbyname(const char *name) {
    static struct hostent *(*real_fn)(const char *) = NULL;
    if (!real_fn) {
        void *h = dlopen("libc.so.6", RTLD_LAZY | RTLD_NOLOAD);
        if (!h) h = dlopen("libc.so.6", RTLD_LAZY);
        real_fn = (struct hostent *(*)(const char *))dlsym(h ? h : RTLD_NEXT, "gethostbyname");
    }
    struct hostent *r = real_fn(name);
    if (r4l_net_debug()) {
        struct timespec ts0; clock_gettime(CLOCK_REALTIME, &ts0);
        fprintf(stderr, "[r4l:net %ld.%03ld] gethostbyname(%s) -> %s h_errno=%d\n",
                (long)ts0.tv_sec, ts0.tv_nsec / 1000000L, name ? name : "(null)",
                r ? "ok" : "NULL", r ? 0 : h_errno);
    }
    return r;
}

struct hostent *r4l_gethostbyname2(const char *name, int af) {
    static struct hostent *(*real_fn)(const char *, int) = NULL;
    if (!real_fn) {
        void *h = dlopen("libc.so.6", RTLD_LAZY | RTLD_NOLOAD);
        if (!h) h = dlopen("libc.so.6", RTLD_LAZY);
        real_fn = (struct hostent *(*)(const char *, int))dlsym(h ? h : RTLD_NEXT, "gethostbyname2");
    }
    struct hostent *r = real_fn(name, af);
    if (r4l_net_debug()) {
        struct timespec ts0; clock_gettime(CLOCK_REALTIME, &ts0);
        fprintf(stderr, "[r4l:net %ld.%03ld] gethostbyname2(%s, af=%d) -> %s h_errno=%d\n",
                (long)ts0.tv_sec, ts0.tv_nsec / 1000000L, name ? name : "(null)", af,
                r ? "ok" : "NULL", r ? 0 : h_errno);
    }
    return r;
}


/* ------------------------------------------- compat signaux bionic <-> glibc
 * bionic x86_64 : sigset_t = masque 64 bits (8 octets) et
 * struct sigaction { int sa_flags; [pad]; handler; unsigned long sa_mask;
 *                    void (*sa_restorer)(void); } = 32 octets.
 * glibc x86_64 : sigset_t = 128 octets et struct sigaction = 152 octets
 * (handler, mask, flags, restorer). Passer le struct bionic tel quel a glibc
 * ecrase la pile (oldact) et fait lire des flags/restorer aleatoires. */

struct r4l_bionic_sigaction {
    int sa_flags;
    int __r4l_pad;
    union {
        void (*handler)(int);
        void (*sigaction_fn)(int, void *, void *);
    } u;
    unsigned long sa_mask;
    void (*sa_restorer)(void);
};

struct r4l_bionic_stack_t {
    void *ss_sp;
    size_t ss_size;
    int ss_flags;
};

static void r4l_bsig_to_glibc(unsigned long bits, sigset_t *out) {
    sigemptyset(out);
    for (int s = 1; s <= 64; s++) {
        if (bits & (1UL << (s - 1))) {
            sigaddset(out, s);
        }
    }
}

static unsigned long r4l_bsig_from_glibc(const sigset_t *in) {
    unsigned long bits = 0;
    for (int s = 1; s <= 64; s++) {
        if (sigismember(in, s)) {
            bits |= 1UL << (s - 1);
        }
    }
    return bits;
}

int r4l_sigemptyset(void *set) {
    if (!set) {
        errno = EINVAL;
        return -1;
    }
    *(unsigned long *)set = 0;
    return 0;
}

int r4l_sigfillset(void *set) {
    if (!set) {
        errno = EINVAL;
        return -1;
    }
    *(unsigned long *)set = ~0UL;
    return 0;
}

int r4l_sigaction(int signum, const void *act, void *oldact) {
    struct sigaction gact, gold;
    struct sigaction *gactp = NULL;
    if (act) {
        const struct r4l_bionic_sigaction *b = (const struct r4l_bionic_sigaction *)act;
        memset(&gact, 0, sizeof gact);
        gact.sa_handler = (sighandler_t)b->u.handler;
        /* On laisse glibc installer son propre restorer x86_64. */
        gact.sa_flags = b->sa_flags & ~0x04000000;
        r4l_bsig_to_glibc(b->sa_mask, &gact.sa_mask);
        gactp = &gact;
    }
    int r = sigaction(signum, gactp, oldact ? &gold : NULL);
    if (r == 0 && oldact) {
        struct r4l_bionic_sigaction *bo = (struct r4l_bionic_sigaction *)oldact;
        memset(bo, 0, sizeof *bo);
        bo->sa_flags = gold.sa_flags;
        bo->u.handler = (void (*)(int))gold.sa_handler;
        bo->sa_mask = r4l_bsig_from_glibc(&gold.sa_mask);
        bo->sa_restorer = NULL;
    }
    return r;
}

int r4l_pthread_sigmask(int how, const void *set, void *oldset) {
    sigset_t gset, gold;
    sigset_t *gp = NULL;
    if (set) {
        r4l_bsig_to_glibc(*(const unsigned long *)set, &gset);
        gp = &gset;
    }
    int r = pthread_sigmask(how, gp, oldset ? &gold : NULL);
    if (r == 0 && oldset) {
        *(unsigned long *)oldset = r4l_bsig_from_glibc(&gold);
    }
    return r;
}

int r4l_sigaltstack(const void *ss, void *old_ss) {
    stack_t gss, gold;
    stack_t *gp = NULL;
    if (ss) {
        const struct r4l_bionic_stack_t *b = (const struct r4l_bionic_stack_t *)ss;
        memset(&gss, 0, sizeof gss);
        gss.ss_sp = b->ss_sp;
        gss.ss_flags = b->ss_flags;
        gss.ss_size = b->ss_size;
        gp = &gss;
    }
    int r = sigaltstack(gp, old_ss ? &gold : NULL);
    if (r == 0 && old_ss) {
        struct r4l_bionic_stack_t *bo = (struct r4l_bionic_stack_t *)old_ss;
        bo->ss_sp = gold.ss_sp;
        bo->ss_size = gold.ss_size;
        bo->ss_flags = gold.ss_flags;
    }
    return r;
}
