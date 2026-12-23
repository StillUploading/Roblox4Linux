/* Pont EGL/GLESv2 Android -> hote (Mesa/X11).
 *
 * libroblox.so importe 17 fonctions EGL et 74 fonctions GLESv2. Le shim
 * resout les fonctions GL/EGL de l'hote via dlopen("libEGL.so.1") et
 * dlopen("libGLESv2.so.2"), cree une fenetre X11 1280x720 et fait pointer
 * eglGetDisplay(EGL_DEFAULT_DISPLAY) sur un EGLDisplay X11 Mesa.
 * eglCreateWindowSurface ignore l'ANativeWindow* Android et utilise la
 * fenetre X11. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <sys/select.h>
#include "r4l_icon.h"

typedef int32_t EGLint;
typedef uint32_t EGLBoolean;
typedef uint32_t EGLenum;
typedef void *EGLDisplay;
typedef void *EGLConfig;
typedef void *EGLSurface;
typedef void *EGLContext;
typedef void *EGLNativeDisplayType;
typedef unsigned long EGLNativeWindowType;

#define EGL_SUCCESS 0x3000
#define EGL_PLATFORM_X11_KHR 0x31D5
#define EGL_DEFAULT_DISPLAY ((EGLNativeDisplayType)0)

static int g_gfx_state = 0; /* 0 = pas init, 1 = ok, -1 = echec */
static void *g_egl_lib = NULL;
static void *g_gles_lib = NULL;
static void *g_x11_lib = NULL;
static void *g_x_dpy = NULL;
static unsigned long g_xwin = 0;
static EGLDisplay g_egl_dpy = NULL;

static void *(*p_eglGetDisplay)(EGLNativeDisplayType) = NULL;
static void *(*p_eglGetProcAddress)(const char *) = NULL;
static void *(*p_eglCreateWindowSurface)(EGLDisplay, EGLConfig, EGLNativeWindowType, const EGLint *) = NULL;
static EGLint (*p_eglGetError)(void) = NULL;
static EGLBoolean (*p_eglInitialize)(EGLDisplay, EGLint *, EGLint *) = NULL;
static EGLBoolean (*p_eglTerminate)(EGLDisplay) = NULL;
static EGLBoolean (*p_eglSwapBuffers)(EGLDisplay, EGLSurface) = NULL;

/* Pointeurs X11 pour l'entree (clavier/souris). */
static int (*x_select_input)(void *, unsigned long, long) = NULL;
static int (*x_next_event)(void *, void *) = NULL;
static int (*x_peek_event)(void *, void *) = NULL;
static int (*x_pending)(void *) = NULL;
static int (*x_set_input_focus)(void *, unsigned long, int, unsigned long) = NULL;
static int (*x_query_keymap)(void *, char *) = NULL;
static int (*x_raise_window)(void *, unsigned long) = NULL;
static int (*x_get_geometry)(void *, unsigned long, unsigned long *, int *, int *, unsigned int *, unsigned int *,
                             unsigned int *, unsigned int *) = NULL;
static unsigned long (*xkb_keycode_to_keysym)(void *, unsigned int, int, int) = NULL;
static int (*x_lookup_string)(void *, char *, int, unsigned long *, void *) = NULL;
static int (*x_set_error_handler)(void *) = NULL;
static int (*x_warp_pointer)(void *, unsigned long, unsigned long, int, int, unsigned int, unsigned int, int, int) = NULL;
static int (*x_grab_pointer)(void *, unsigned long, int, unsigned int, int, int, unsigned long, unsigned long, unsigned long) = NULL;
static int (*x_ungrab_pointer)(void *, unsigned long) = NULL;
static int (*x_define_cursor)(void *, unsigned long, unsigned long) = NULL;
static int (*x_undefine_cursor)(void *, unsigned long) = NULL;
static unsigned long g_empty_cursor = 0;
static int (*g_x_flush)(void *) = NULL;
static unsigned long (*x_create_bitmap_from_data)(void *, unsigned long, const char *, unsigned int, unsigned int) = NULL;
static unsigned long (*x_create_pixmap_cursor)(void *, unsigned long, unsigned long, void *, void *, unsigned int, unsigned int) = NULL;
static int g_mouse_locked = 0;
static int g_pointer_grabbed = 0;
int r4l_host_win_w = 1280;
int r4l_host_win_h = 720;
static int g_fullscreen = 0;
static unsigned long g_root_win = 0;
static int (*x_send_event)(void *, unsigned long, int, unsigned long, void *) = NULL;
static unsigned long (*x_intern_atom)(void *, const char *, int) = NULL;
static int (*x_change_property)(void *, unsigned long, unsigned long, unsigned long, int, int, const void *, int) = NULL;
static int (*x_move_resize_window)(void *, unsigned long, int, int, unsigned int, unsigned int) = NULL;
static int (*x_set_wm_protocols)(void *, unsigned long, unsigned long *, int) = NULL;
static unsigned long g_wm_delete_atom = 0;
static int g_window_closed = 0;

/* Vrai quand l'utilisateur a ferme la fenetre (bouton du WM ou destruction X11). */
int r4l_window_closed(void) {
    return g_window_closed;
}

/* Bascule plein ecran EWMH (_NET_WM_STATE_FULLSCREEN). */
static void set_fullscreen(int on) {
    if (!g_x_dpy || !g_xwin || !x_send_event || !x_intern_atom || !g_root_win) {
        return;
    }
    unsigned long prop = x_intern_atom(g_x_dpy, "_NET_WM_STATE", 0);
    unsigned long fs = x_intern_atom(g_x_dpy, "_NET_WM_STATE_FULLSCREEN", 0);
    if (!prop || !fs) {
        return;
    }
    union { long l[24]; unsigned char b[192]; } ev;
    memset(&ev, 0, sizeof(ev));
    /* XClientMessageEvent (64-bit) : type@0, serial@8, send_event@16,
     * display@24, window@32, message_type@40, format@48, data@56. */
    ev.l[0] = 33; /* ClientMessage */
    ev.l[4] = (long)g_xwin;
    ev.l[5] = (long)prop;
    ev.l[6] = 32; /* format */
    ev.l[7] = on ? 1 : 0; /* _NET_WM_STATE_ADD / REMOVE */
    ev.l[8] = (long)fs;
    ev.l[9] = 0;
    ev.l[10] = 1;
    x_send_event(g_x_dpy, g_root_win, 0, (1UL << 20) | (1UL << 19), ev.b);
    if (g_x_flush) {
        g_x_flush(g_x_dpy);
    }
    g_fullscreen = on ? 1 : 0;
}

/* Taille courante de la fenetre hote (mise a jour par lecture X11). */
void r4l_gfx_get_size(int *w, int *h) {
    if (g_x_dpy && g_xwin && x_get_geometry) {
        unsigned long rw;
        int gx, gy;
        unsigned int ww = 0, hh = 0, bw = 0, depth = 0;
        if (x_get_geometry(g_x_dpy, g_xwin, &rw, &gx, &gy, &ww, &hh, &bw, &depth) && ww > 0 && hh > 0) {
            r4l_host_win_w = (int)ww;
            r4l_host_win_h = (int)hh;
        }
    }
    if (w) *w = r4l_host_win_w;
    if (h) *h = r4l_host_win_h;
}

static int x_ignore_error(void *dpy, void *ev) {
    (void)dpy;
    (void)ev;
    return 0;
}
static unsigned long g_swap_count = 0;
static double g_swap_t0 = 0.0;

static int gfx_verbose(void) {
    static int v = -1;
    if (v < 0) {
        const char *e = getenv("R4L_GFX_DEBUG");
        v = (e && *e && *e != '0') ? 1 : 0;
    }
    return v;
}

static void gfx_log(const char *msg) {
    if (gfx_verbose()) {
        fprintf(stderr, "[r4l:gfx] %s\n", msg);
    }
}

static void gfx_init(void) {
    if (g_gfx_state != 0) {
        return;
    }
    g_gfx_state = -1;
    g_egl_lib = dlopen("libEGL.so.1", RTLD_NOW | RTLD_GLOBAL);
    if (!g_egl_lib) {
        fprintf(stderr, "[r4l:gfx] dlopen libEGL.so.1: %s\n", dlerror());
        return;
    }
    g_gles_lib = dlopen("libGLESv2.so.2", RTLD_NOW | RTLD_GLOBAL);
    if (!g_gles_lib) {
        fprintf(stderr, "[r4l:gfx] dlopen libGLESv2.so.2: %s\n", dlerror());
        return;
    }
    g_x11_lib = dlopen("libX11.so.6", RTLD_NOW | RTLD_GLOBAL);
    if (!g_x11_lib) {
        fprintf(stderr, "[r4l:gfx] dlopen libX11.so.6: %s\n", dlerror());
        return;
    }
    p_eglGetDisplay = (void *(*)(EGLNativeDisplayType))dlsym(g_egl_lib, "eglGetDisplay");
    p_eglGetProcAddress = (void *(*)(const char *))dlsym(g_egl_lib, "eglGetProcAddress");
    p_eglCreateWindowSurface =
        (void *(*)(EGLDisplay, EGLConfig, EGLNativeWindowType, const EGLint *))dlsym(g_egl_lib, "eglCreateWindowSurface");
    p_eglGetError = (EGLint (*)(void))dlsym(g_egl_lib, "eglGetError");
    p_eglInitialize = (EGLBoolean (*)(EGLDisplay, EGLint *, EGLint *))dlsym(g_egl_lib, "eglInitialize");
    p_eglTerminate = (EGLBoolean (*)(EGLDisplay))dlsym(g_egl_lib, "eglTerminate");
    p_eglSwapBuffers = (EGLBoolean (*)(EGLDisplay, EGLSurface))dlsym(g_egl_lib, "eglSwapBuffers");
    if (!p_eglGetDisplay || !p_eglGetProcAddress || !p_eglCreateWindowSurface) {
        fprintf(stderr, "[r4l:gfx] symboles EGL introuvables\n");
        return;
    }

    /* Fenetre X11 hote. */
    typedef void *(*XOpenDisplay_t)(const char *);
    typedef unsigned long (*XDefaultRootWindow_t)(void *);
    typedef unsigned long (*XCreateSimpleWindow_t)(void *, unsigned long, int, int, unsigned int, unsigned int,
                                                  unsigned int, unsigned long, unsigned long);
    typedef int (*XMapWindow_t)(void *, unsigned long);
    typedef int (*XStoreName_t)(void *, unsigned long, const char *);
    typedef int (*XFlush_t)(void *);
    typedef int (*XSync_t)(void *, int);
    XOpenDisplay_t x_open = (XOpenDisplay_t)dlsym(g_x11_lib, "XOpenDisplay");
    XDefaultRootWindow_t x_root = (XDefaultRootWindow_t)dlsym(g_x11_lib, "XDefaultRootWindow");
    XCreateSimpleWindow_t x_create = (XCreateSimpleWindow_t)dlsym(g_x11_lib, "XCreateSimpleWindow");
    XMapWindow_t x_map = (XMapWindow_t)dlsym(g_x11_lib, "XMapWindow");
    XStoreName_t x_name = (XStoreName_t)dlsym(g_x11_lib, "XStoreName");
    XFlush_t x_flush = (XFlush_t)dlsym(g_x11_lib, "XFlush");
    g_x_flush = (int (*)(void *))x_flush;
    XSync_t x_sync = (XSync_t)dlsym(g_x11_lib, "XSync");
    typedef int (*XInitThreads_t)(void);
    XInitThreads_t x_init_threads = (XInitThreads_t)dlsym(g_x11_lib, "XInitThreads");
    if (x_init_threads) {
        x_init_threads();
    }
    x_select_input = (int (*)(void *, unsigned long, long))dlsym(g_x11_lib, "XSelectInput");
    x_next_event = (int (*)(void *, void *))dlsym(g_x11_lib, "XNextEvent");
    x_peek_event = (int (*)(void *, void *))dlsym(g_x11_lib, "XPeekEvent");
    x_pending = (int (*)(void *))dlsym(g_x11_lib, "XPending");
    x_set_input_focus = (int (*)(void *, unsigned long, int, unsigned long))dlsym(g_x11_lib, "XSetInputFocus");
    x_query_keymap = (int (*)(void *, char *))dlsym(g_x11_lib, "XQueryKeymap");
    x_raise_window = (int (*)(void *, unsigned long))dlsym(g_x11_lib, "XRaiseWindow");
    x_get_geometry = (int (*)(void *, unsigned long, unsigned long *, int *, int *, unsigned int *, unsigned int *,
                              unsigned int *, unsigned int *))dlsym(g_x11_lib, "XGetGeometry");
    xkb_keycode_to_keysym = (unsigned long (*)(void *, unsigned int, int, int))dlsym(g_x11_lib, "XkbKeycodeToKeysym");
    x_lookup_string = (int (*)(void *, char *, int, unsigned long *, void *))dlsym(g_x11_lib, "XLookupString");
    x_warp_pointer = (int (*)(void *, unsigned long, unsigned long, int, int, unsigned int, unsigned int, int, int))dlsym(g_x11_lib, "XWarpPointer");
    x_grab_pointer = (int (*)(void *, unsigned long, int, unsigned int, int, int, unsigned long, unsigned long, unsigned long))dlsym(g_x11_lib, "XGrabPointer");
    x_ungrab_pointer = (int (*)(void *, unsigned long))dlsym(g_x11_lib, "XUngrabPointer");
    x_define_cursor = (int (*)(void *, unsigned long, unsigned long))dlsym(g_x11_lib, "XDefineCursor");
    x_undefine_cursor = (int (*)(void *, unsigned long))dlsym(g_x11_lib, "XUndefineCursor");
    x_create_bitmap_from_data = (unsigned long (*)(void *, unsigned long, const char *, unsigned int, unsigned int))dlsym(g_x11_lib, "XCreateBitmapFromData");
    x_create_pixmap_cursor = (unsigned long (*)(void *, unsigned long, unsigned long, void *, void *, unsigned int, unsigned int))dlsym(g_x11_lib, "XCreatePixmapCursor");
    x_send_event = (int (*)(void *, unsigned long, int, unsigned long, void *))dlsym(g_x11_lib, "XSendEvent");
    x_intern_atom = (unsigned long (*)(void *, const char *, int))dlsym(g_x11_lib, "XInternAtom");
    x_change_property = (int (*)(void *, unsigned long, unsigned long, unsigned long, int, int, const void *, int))dlsym(g_x11_lib, "XChangeProperty");
    x_move_resize_window = (int (*)(void *, unsigned long, int, int, unsigned int, unsigned int))dlsym(g_x11_lib, "XMoveResizeWindow");
    x_set_wm_protocols = (int (*)(void *, unsigned long, unsigned long *, int))dlsym(g_x11_lib, "XSetWMProtocols");
    if (!x_open || !x_root || !x_create || !x_map) {
        fprintf(stderr, "[r4l:gfx] symboles X11 introuvables\n");
        return;
    }
    x_set_error_handler = (int (*)(void *))dlsym(g_x11_lib, "XSetErrorHandler");
    if (x_set_error_handler) {
        x_set_error_handler((void *)x_ignore_error);
    }
    const char *disp = getenv("DISPLAY");
    if (!disp || !*disp) {
        disp = ":0.0";
    }
    g_x_dpy = x_open(disp);
    if (!g_x_dpy) {
        fprintf(stderr, "[r4l:gfx] XOpenDisplay(%s) a echoue\n", disp);
        return;
    }
    unsigned long root = x_root(g_x_dpy);
    g_root_win = root;
    g_xwin = x_create(g_x_dpy, root, 0, 0, 1280, 720, 0, 0, 0);
    if (g_xwin) {
        if (x_name) {
            x_name(g_x_dpy, g_xwin, "Roblox4Linux Player");
        }
        /* Icone de fenetre / barre des taches : logo r4l (_NET_WM_ICON). */
        if (x_intern_atom && x_change_property) {
            unsigned long icon_atom = x_intern_atom(g_x_dpy, "_NET_WM_ICON", 0);
            if (icon_atom) {
                static unsigned long icon_data[2 + R4L_ICON_SIZE * R4L_ICON_SIZE];
                icon_data[0] = R4L_ICON_SIZE;
                icon_data[1] = R4L_ICON_SIZE;
                for (int i = 0; i < R4L_ICON_SIZE * R4L_ICON_SIZE; i++)
                    icon_data[2 + i] = (unsigned long)r4l_icon_argb[i];
                x_change_property(g_x_dpy, g_xwin, icon_atom, 6 /* XA_CARDINAL */, 32, 0,
                                  icon_data, 2 + R4L_ICON_SIZE * R4L_ICON_SIZE);
            }
        }
        /* Annonce WM_DELETE_WINDOW : fermer la fenetre envoie un ClientMessage
         * que r4l_input_poll traduit en demande de sortie propre. */
        if (x_intern_atom && x_set_wm_protocols) {
            g_wm_delete_atom = x_intern_atom(g_x_dpy, "WM_DELETE_WINDOW", 0);
            if (g_wm_delete_atom) {
                x_set_wm_protocols(g_x_dpy, g_xwin, &g_wm_delete_atom, 1);
            }
        }
        const char *fs_env = getenv("R4L_FULLSCREEN");
        int want_fs = !(fs_env && *fs_env == '0');
        if (want_fs && x_change_property && x_intern_atom) {
            /* Demande plein ecran avant le map : le WM (XFWM4) l'applique
             * directement a l'affichage de la fenetre. */
            unsigned long prop = x_intern_atom(g_x_dpy, "_NET_WM_STATE", 0);
            unsigned long fs = x_intern_atom(g_x_dpy, "_NET_WM_STATE_FULLSCREEN", 0);
            if (prop && fs) {
                x_change_property(g_x_dpy, g_xwin, prop, 4 /* XA_ATOM */, 32, 0, &fs, 1);
                g_fullscreen = 1;
            }
        }
        x_map(g_x_dpy, g_xwin);
        if (x_select_input) {
            /* KeyPress|KeyRelease|ButtonPress|ButtonRelease|PointerMotion|Exposure|StructureNotify|FocusChange */
            x_select_input(g_x_dpy, g_xwin, (1L << 0) | (1L << 1) | (1L << 2) | (1L << 3) | (1L << 6) |
                                                   (1L << 15) | (1L << 17) | (1L << 21));
        }
        /* Curseur Linux masque prepare (applique seulement quand le moteur
         * capture la souris : 1re personne / clic droit). Hors capture, on
         * garde le curseur X11 car les menus Roblox n'en dessinent pas. */
        if (x_define_cursor && x_create_bitmap_from_data && x_create_pixmap_cursor) {
            static const char empty_bits[8] = {0};
            unsigned long bm = x_create_bitmap_from_data(g_x_dpy, g_xwin, empty_bits, 1, 1);
            if (bm) {
                struct { unsigned long pixel; unsigned short red, green, blue; char flags; char pad; } fg, bg;
                memset(&fg, 0, sizeof(fg)); memset(&bg, 0, sizeof(bg));
                g_empty_cursor = x_create_pixmap_cursor(g_x_dpy, bm, bm, &fg, &bg, 0, 0);
            }
        }
        if (x_sync) {
            x_sync(g_x_dpy, 0);
        } else if (x_flush) {
            x_flush(g_x_dpy);
        }
        if (x_raise_window) {
            x_raise_window(g_x_dpy, g_xwin);
        }
        if (x_set_input_focus) {
            x_set_input_focus(g_x_dpy, g_xwin, 1 /* RevertToParent */, 0 /* CurrentTime */);
        }
        if (x_flush) {
            x_flush(g_x_dpy);
        }
        if (g_fullscreen && x_send_event) {
            /* Certains WM ignorent la propriete initiale : renvoyer la demande. */
            set_fullscreen(1);
            if (x_sync) {
                x_sync(g_x_dpy, 0);
            }
        }
        r4l_gfx_get_size(NULL, NULL);
    }

    /* EGLDisplay X11 Mesa. */
    void *(*get_platform_display)(EGLenum, void *, const int32_t *) =
        (void *(*)(EGLenum, void *, const int32_t *))dlsym(g_egl_lib, "eglGetPlatformDisplayEXT");
    if (!get_platform_display) {
        get_platform_display =
            (void *(*)(EGLenum, void *, const int32_t *))p_eglGetProcAddress("eglGetPlatformDisplayEXT");
    }
    if (get_platform_display) {
        g_egl_dpy = get_platform_display(EGL_PLATFORM_X11_KHR, g_x_dpy, NULL);
    }
    if (!g_egl_dpy) {
        g_egl_dpy = p_eglGetDisplay((EGLNativeDisplayType)g_x_dpy);
    }
    if (!g_egl_dpy) {
        fprintf(stderr, "[r4l:gfx] eglGetDisplay X11 a echoue (err 0x%x)\n",
                p_eglGetError ? (unsigned)p_eglGetError() : 0u);
        return;
    }
    g_gfx_state = 1;
    gfx_log("EGL/GLES hote initialise (X11/Mesa, fenetre 1280x720)");
}

static EGLBoolean (*p_eglQuerySurface)(EGLDisplay, EGLSurface, EGLint, EGLint *) = NULL;
EGLBoolean eglQuerySurface(EGLDisplay dpy, EGLSurface surf, EGLint attr, EGLint *val) {
    if (!p_eglQuerySurface && g_egl_lib) {
        p_eglQuerySurface = (EGLBoolean (*)(EGLDisplay, EGLSurface, EGLint, EGLint *))dlsym(g_egl_lib, "eglQuerySurface");
    }
    EGLBoolean r = p_eglQuerySurface ? p_eglQuerySurface(dpy, surf, attr, val) : 0;
    static int dbg = -1;
    if (dbg < 0) dbg = gfx_verbose();
    if (dbg && (attr == 0x3057 || attr == 0x3056) && val) {
        static unsigned long n = 0;
        if (n < 30 || n % 200 == 0) {
            fprintf(stderr, "[r4l:gfx] eglQuerySurface(%s)=%d n=%lu\n", attr == 0x3057 ? "WIDTH" : "HEIGHT", *val, n);
        }
        n++;
    }
    return r;
}
static void (*p_glViewport)(int, int, int, int) = NULL;
static unsigned long g_vp_count = 0;
static void r4l_glViewport(int x, int y, int w, int h) {
    if (!p_glViewport && g_gles_lib) {
        p_glViewport = (void (*)(int, int, int, int))dlsym(g_gles_lib, "glViewport");
    }
    if (gfx_verbose() && (g_vp_count < 200 || g_vp_count % 300 == 0)) {
        fprintf(stderr, "[r4l:gfx] glViewport(%d,%d,%d,%d) n=%lu swap=%lu\n", x, y, w, h, g_vp_count, g_swap_count);
    }
    g_vp_count++;
    if (p_glViewport) p_glViewport(x, y, w, h);
}
static void (*p_glScissor)(int, int, int, int) = NULL;
static void r4l_glScissor(int x, int y, int w, int h) {
    if (!p_glScissor && g_gles_lib) {
        p_glScissor = (void (*)(int, int, int, int))dlsym(g_gles_lib, "glScissor");
    }
    if (p_glScissor) p_glScissor(x, y, w, h);
}

EGLDisplay eglGetDisplay(EGLNativeDisplayType display_id) {
    (void)display_id;
    gfx_init();
    return g_egl_dpy;
}

EGLBoolean eglInitialize(EGLDisplay dpy, EGLint *major, EGLint *minor) {
    gfx_init();
    if (g_gfx_state != 1) {
        return 0;
    }
    if (!dpy) {
        dpy = g_egl_dpy;
    }
    return p_eglInitialize(dpy, major, minor);
}

EGLBoolean eglTerminate(EGLDisplay dpy) {
    if (g_gfx_state != 1) {
        return 0;
    }
    if (!dpy) {
        dpy = g_egl_dpy;
    }
    return p_eglTerminate ? p_eglTerminate(dpy) : 1;
}

EGLSurface eglCreateWindowSurface(EGLDisplay dpy, EGLConfig config, EGLNativeWindowType win,
                                  const EGLint *attrib_list) {
    (void)win;
    gfx_init();
    if (g_gfx_state != 1) {
        return NULL;
    }
    if (!dpy) {
        dpy = g_egl_dpy;
    }
    return p_eglCreateWindowSurface(dpy, config, (EGLNativeWindowType)g_xwin, attrib_list);
}

static double gfx_now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec / 1e9;
}

EGLBoolean eglSwapBuffers(EGLDisplay dpy, EGLSurface surf) {
    if (g_gfx_state != 1 || !p_eglSwapBuffers) {
        return 0;
    }
    if (!dpy) {
        dpy = g_egl_dpy;
    }
    if (gfx_verbose() && surf) {
        static EGLSurface last_s = NULL;
        static EGLint last_w = -1, last_h = -1;
        if (!last_s) last_s = surf;
        EGLint sw = 0, sh = 0;
        EGLBoolean (*qs)(EGLDisplay, EGLSurface, EGLint, EGLint *) =
            (EGLBoolean (*)(EGLDisplay, EGLSurface, EGLint, EGLint *))dlsym(g_egl_lib, "eglQuerySurface");
        if (qs && qs(dpy, last_s, 0x3057, &sw) && qs(dpy, last_s, 0x3056, &sh)) {
            if (sw != last_w || sh != last_h) {
                fprintf(stderr, "[r4l:gfx] EGL surface size = %dx%d (swap=%lu)\n", sw, sh, g_swap_count);
                last_w = sw; last_h = sh;
            }
        }
    }
    EGLBoolean r = p_eglSwapBuffers(dpy, surf);
    if (g_swap_count == 0) {
        g_swap_t0 = gfx_now();
    }
    g_swap_count++;
    if (gfx_verbose() && (g_swap_count == 1 || g_swap_count % 60 == 0)) {
        double dt = gfx_now() - g_swap_t0;
        double fps = dt > 0.0 ? (double)(g_swap_count - 1) / dt : 0.0;
        fprintf(stderr, "[r4l:gfx] eglSwapBuffers frame=%lu fps=%.1f err=0x%x\n", g_swap_count, fps,
                p_eglGetError ? (unsigned)p_eglGetError() : 0u);
    }
    return r;
}

/* eglGetProcAddress : renvoie nos wrappers pour les fonctions EGL
 * utilisees par le moteur, sinon interroge l'hote. */
static void *host_get_proc(const char *name) {
    void *p = NULL;
    if (p_eglGetProcAddress) {
        p = p_eglGetProcAddress(name);
    }
    if (!p && g_egl_lib) {
        p = dlsym(g_egl_lib, name);
    }
    if (!p && g_gles_lib) {
        p = dlsym(g_gles_lib, name);
    }
    return p;
}

void *eglGetProcAddress(const char *name) {
    if (!name) {
        return NULL;
    }
    if (strcmp(name, "glViewport") == 0) {
        return (void *)r4l_glViewport;
    }
    if (strcmp(name, "eglQuerySurface") == 0) {
        return (void *)eglQuerySurface;
    }
    if (strcmp(name, "glScissor") == 0) {
        return (void *)r4l_glScissor;
    }
    if (strcmp(name, "eglGetDisplay") == 0) {
        return (void *)eglGetDisplay;
    }
    if (strcmp(name, "eglInitialize") == 0) {
        return (void *)eglInitialize;
    }
    if (strcmp(name, "eglTerminate") == 0) {
        return (void *)eglTerminate;
    }
    if (strcmp(name, "eglCreateWindowSurface") == 0) {
        return (void *)eglCreateWindowSurface;
    }
    if (strcmp(name, "eglGetProcAddress") == 0) {
        return (void *)eglGetProcAddress;
    }
    if (strcmp(name, "eglSwapBuffers") == 0) {
        return (void *)eglSwapBuffers;
    }
    gfx_init();
    return host_get_proc(name);
}

/* Point d'entree unique utilise par stubs.rs : renvoie l'adresse de la
 * fonction demandee (wrapper pour EGL, hote direct pour GLES/le reste). */
unsigned long r4l_gfx_lookup(const char *name) {
    if (!name) {
        return 0;
    }
    if (strcmp(name, "eglGetDisplay") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglGetDisplay;
    }
    if (strcmp(name, "eglInitialize") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglInitialize;
    }
    if (strcmp(name, "eglTerminate") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglTerminate;
    }
    if (strcmp(name, "eglCreateWindowSurface") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglCreateWindowSurface;
    }
    if (strcmp(name, "eglGetProcAddress") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglGetProcAddress;
    }
    if (strcmp(name, "eglSwapBuffers") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglSwapBuffers;
    }
    if (strcmp(name, "glViewport") == 0) {
        return (unsigned long)(uintptr_t)(void *)r4l_glViewport;
    }
    if (strcmp(name, "eglQuerySurface") == 0) {
        return (unsigned long)(uintptr_t)(void *)eglQuerySurface;
    }
    if (strcmp(name, "glScissor") == 0) {
        return (unsigned long)(uintptr_t)(void *)r4l_glScissor;
    }
    gfx_init();
    if (g_gfx_state != 1) {
        return 0;
    }
    void *p = NULL;
    if (strncmp(name, "egl", 3) == 0) {
        p = dlsym(g_egl_lib, name);
    } else if (strncmp(name, "gl", 2) == 0) {
        p = dlsym(g_gles_lib, name);
    }
    if (!p) {
        p = host_get_proc(name);
    }
    if (p) {
        gfx_log(name);
    }
    return (unsigned long)(uintptr_t)p;
}


/* ------------------------------------------------------------------ entree */

/* Evenement normalise lu par le runtime Rust (r4l_input_poll). */
typedef struct {
    int32_t type; /* 1=clavier, 2=mouvement souris, 3=bouton souris, 4=molette */
    int32_t i0, i1, i2, i3;
    float f0, f1, f2, f3;
} R4lInputEvent;

#define R4L_EV_KEY 1
#define R4L_EV_MOVE 2
#define R4L_EV_BUTTON 3
#define R4L_EV_WHEEL 4

/* Conversion code clavier X11 (evdev+8) -> Android KeyEvent.KEYCODE_*.
 * Basee sur la position physique (evdev) pour rester correcte sur AZERTY et
 * les autres dispositions (le moteur utilise de toute facon le scan code). */
static int32_t xkeycode_to_android(unsigned int xk) {
    int ev = (int)xk - 8;
    if (ev >= 2 && ev <= 10) return 7 + (ev - 1);   /* 1..9 -> 8..16 */
    if (ev == 11) return 7;                          /* 0 */
    if (ev >= 16 && ev <= 18) return 45 + (ev - 16); /* Q W E -> 45 51 33? */
    /* table explicite evdev -> Android keycode (QWERTY physique) */
    switch (ev) {
        case 16: return 45; /* Q */
        case 17: return 51; /* W */
        case 18: return 33; /* E */
        case 19: return 46; /* R */
        case 20: return 48; /* T */
        case 21: return 53; /* Y */
        case 22: return 49; /* U */
        case 23: return 37; /* I */
        case 24: return 43; /* O */
        case 25: return 44; /* P */
        case 30: return 29; /* A */
        case 31: return 47; /* S */
        case 32: return 32; /* D */
        case 33: return 34; /* F */
        case 34: return 35; /* G */
        case 35: return 36; /* H */
        case 36: return 38; /* J */
        case 37: return 39; /* K */
        case 38: return 40; /* L */
        case 44: return 54; /* Z */
        case 45: return 52; /* X */
        case 46: return 31; /* C */
        case 47: return 50; /* V */
        case 48: return 30; /* B */
        case 49: return 42; /* N */
        case 50: return 41; /* M */
        case 1: return 111;  /* Esc */
        case 14: return 67;  /* Backspace */
        case 15: return 61;  /* Tab */
        case 28: return 66;  /* Enter */
        case 57: return 62;  /* Space */
        case 42: return 59;  /* Left Shift */
        case 54: return 60;  /* Right Shift */
        case 29: return 113; /* Left Ctrl */
        case 97: return 114; /* Right Ctrl */
        case 56: return 57;  /* Left Alt */
        case 100: return 58; /* Right Alt */
        case 125: return 117;/* Super */
        case 58: return 115; /* CapsLock */
        case 103: return 19; /* Up */
        case 105: return 21; /* Left */
        case 106: return 22; /* Right */
        case 108: return 20; /* Down */
        case 102: return 122;/* Home */
        case 107: return 123;/* End */
        case 104: return 92; /* PageUp */
        case 109: return 93; /* PageDown */
        case 110: return 124;/* Insert */
        case 111: return 112;/* Delete */
        case 12: return 69;  /* minus */
        case 13: return 70;  /* equal */
        case 26: return 71;  /* left bracket */
        case 27: return 72;  /* right bracket */
        case 43: return 73;  /* backslash */
        case 39: return 74;  /* semicolon */
        case 40: return 75;  /* apostrophe */
        case 41: return 68;  /* grave */
        case 51: return 55;  /* comma */
        case 52: return 56;  /* period */
        case 53: return 76;  /* slash */
        default: break;
    }
    if (ev >= 59 && ev <= 68) return 131 + (ev - 59); /* F1..F10 */
    if (ev == 87) return 133; /* F11 */
    if (ev == 88) return 134; /* F12 */
    return 0;
}

static int32_t xkey_to_android(unsigned long ks) {
    if (ks >= 'a' && ks <= 'z') {
        return 29 + (int32_t)(ks - 'a');
    }
    if (ks >= 'A' && ks <= 'Z') {
        return 29 + (int32_t)(ks - 'A');
    }
    if (ks >= '0' && ks <= '9') {
        return 7 + (int32_t)(ks - '0');
    }
    switch (ks) {
        case ' ': return 62;
        case 0xff0d: return 66;  /* Return */
        case 0xff08: return 67;  /* BackSpace */
        case 0xff09: return 61;  /* Tab */
        case 0xff1b: return 111; /* Escape */
        case 0xffff: return 112; /* Delete */
        case 0xff51: return 19;  /* Left */
        case 0xff52: return 20;  /* Up */
        case 0xff53: return 21;  /* Right */
        case 0xff54: return 22;  /* Down */
        case 0xff50: return 122; /* Home */
        case 0xff57: return 123; /* End */
        case 0xff55: return 92;  /* Page_Up */
        case 0xff56: return 93;  /* Page_Down */
        case 0xff63: return 124; /* Insert */
        case 0xffe1: return 59;  /* Shift_L */
        case 0xffe2: return 60;  /* Shift_R */
        case 0xffe3: return 113; /* Control_L */
        case 0xffe4: return 114; /* Control_R */
        case 0xffe9: return 57;  /* Alt_L */
        case 0xffea: return 58;  /* Alt_R */
        case 0xffeb: return 117; /* Super_L */
        case 0xffec: return 118; /* Super_R */
        case 0xffe5: return 115; /* Caps_Lock */
        case 0x2d: return 69;    /* minus */
        case 0x3d: return 70;    /* equal */
        case 0x5b: return 71;    /* bracketleft */
        case 0x5d: return 72;    /* bracketright */
        case 0x5c: return 73;    /* backslash */
        case 0x3b: return 74;    /* semicolon */
        case 0x27: return 75;    /* apostrophe */
        case 0x60: return 68;    /* grave */
        case 0x2c: return 55;    /* comma */
        case 0x2e: return 56;    /* period */
        case 0x2f: return 76;    /* slash */
        default:
            if (ks >= 0xffbe && ks <= 0xffc9) {
                return 131 + (int32_t)(ks - 0xffbe); /* F1..F12 */
            }
            return 0;
    }
}

/* File de texte saisie au clavier (caracteres imprimables, encodes en
 * Latin-1 par XLookupString), consommee par le runtime Rust pour les
 * champs texte Roblox (nativePassText). */
static char g_text_queue[512];
static int g_text_len = 0;
static int g_paste_requested = 0;

/* Signale une demande de collage (Ctrl+V / Ctrl+Shift+V / Shift+Insert). */
int r4l_input_take_paste(void) {
    int v = g_paste_requested;
    g_paste_requested = 0;
    return v;
}

/* Lit le texte (UTF-8) du presse-papiers X11 (selection CLIPBOARD) sur une
 * connexion X11 dediee pour ne pas perturber la file d'evenements du jeu.
 * Retourne le nombre d'octets ecrits dans out (sans NUL final). */
int r4l_clipboard_get_text(char *out, int cap) {
    if (!out || cap <= 1 || !g_x11_lib || !g_x_dpy) {
        return 0;
    }
    typedef void *(*XOpenDisplay_t)(const char *);
    typedef unsigned long (*XDefaultRootWindow_t)(void *);
    typedef unsigned long (*XCreateSimpleWindow_t)(void *, unsigned long, int, int, unsigned int, unsigned int,
                                                  unsigned int, unsigned long, unsigned long);
    typedef unsigned long (*XInternAtom_t)(void *, const char *, int);
    typedef int (*XConvertSelection_t)(void *, unsigned long, unsigned long, unsigned long, unsigned long, unsigned long);
    typedef int (*XFlush_t)(void *);
    typedef int (*XConnectionNumber_t)(void *);
    typedef int (*XNextEvent_t)(void *, void *);
    typedef int (*XGetWindowProperty_t)(void *, unsigned long, unsigned long, long, long, int, unsigned long,
                                        unsigned long *, int *, unsigned long *, unsigned long *, unsigned char **);
    typedef int (*XFree_t)(void *);
    typedef int (*XCloseDisplay_t)(void *);
    XOpenDisplay_t c_open = (XOpenDisplay_t)dlsym(g_x11_lib, "XOpenDisplay");
    XDefaultRootWindow_t c_root = (XDefaultRootWindow_t)dlsym(g_x11_lib, "XDefaultRootWindow");
    XCreateSimpleWindow_t c_create = (XCreateSimpleWindow_t)dlsym(g_x11_lib, "XCreateSimpleWindow");
    XInternAtom_t c_atom = (XInternAtom_t)dlsym(g_x11_lib, "XInternAtom");
    XConvertSelection_t c_convert = (XConvertSelection_t)dlsym(g_x11_lib, "XConvertSelection");
    XFlush_t c_flush = (XFlush_t)dlsym(g_x11_lib, "XFlush");
    XConnectionNumber_t c_conn = (XConnectionNumber_t)dlsym(g_x11_lib, "XConnectionNumber");
    XNextEvent_t c_next = (XNextEvent_t)dlsym(g_x11_lib, "XNextEvent");
    XGetWindowProperty_t c_getprop = (XGetWindowProperty_t)dlsym(g_x11_lib, "XGetWindowProperty");
    XFree_t c_free = (XFree_t)dlsym(g_x11_lib, "XFree");
    XCloseDisplay_t c_close = (XCloseDisplay_t)dlsym(g_x11_lib, "XCloseDisplay");
    if (!c_open || !c_root || !c_create || !c_atom || !c_convert || !c_flush || !c_conn ||
        !c_next || !c_getprop || !c_free || !c_close) {
        return 0;
    }
    const char *disp = getenv("DISPLAY");
    if (!disp || !*disp) disp = ":0.0";
    void *dpy = c_open(disp);
    if (!dpy) return 0;
    unsigned long root = c_root(dpy);
    unsigned long win = c_create(dpy, root, 0, 0, 1, 1, 0, 0, 0);
    if (!win) { c_close(dpy); return 0; }
    unsigned long clipboard = c_atom(dpy, "CLIPBOARD", 0);
    unsigned long property = c_atom(dpy, "R4L_CLIPBOARD", 0);
    unsigned long targets[2];
    targets[0] = c_atom(dpy, "UTF8_STRING", 0);
    targets[1] = c_atom(dpy, "STRING", 0);
    int got = 0;
    for (int ti = 0; ti < 2 && !got; ti++) {
        if (!targets[ti]) continue;
        c_convert(dpy, clipboard, targets[ti], property, win, 0);
        c_flush(dpy);
        int fd = c_conn(dpy);
        int done = 0;
        for (int tries = 0; tries < 20 && !done; tries++) {
            fd_set rfds;
            FD_ZERO(&rfds);
            FD_SET(fd, &rfds);
            struct timeval tv;
            tv.tv_sec = 0;
            tv.tv_usec = 50000; /* 50 ms, ~1 s max */
            int r = select(fd + 1, &rfds, NULL, NULL, &tv);
            if (r <= 0) continue;
            /* SelectionNotify ou autre evenement sur la connexion dediee. */
            union { long l[32]; unsigned char b[256]; } ev;
            memset(&ev, 0, sizeof(ev));
            c_next(dpy, ev.b);
            if ((int)ev.l[0] == 31) { /* SelectionNotify */
                unsigned long prop = (unsigned long)ev.l[7];
                if (prop) {
                    unsigned long actual_type = 0, nitems = 0, bytes_after = 0;
                    int actual_format = 0;
                    unsigned char *data = NULL;
                    long long_len = (cap + 3) / 4;
                    if (c_getprop(dpy, win, prop, 0, long_len, 1, 0, &actual_type,
                                  &actual_format, &nitems, &bytes_after, &data) == 0 && data) {
                        if (actual_format == 8 && nitems > 0) {
                            int n = (int)nitems;
                            if (n > cap - 1) n = cap - 1;
                            memcpy(out, data, (size_t)n);
                            out[n] = '\0';
                            got = n;
                        }
                        c_free(data);
                    }
                }
                done = 1;
            }
        }
    }
    c_close(dpy);
    return got;
}

int r4l_input_take_text(char *out, int cap) {
    if (!out || cap <= 0 || g_text_len <= 0) {
        return 0;
    }
    int n = g_text_len < cap ? g_text_len : cap;
    memcpy(out, g_text_queue, (size_t)n);
    if (n < g_text_len) {
        memmove(g_text_queue, g_text_queue + n, (size_t)(g_text_len - n));
    }
    g_text_len -= n;
    return n;
}

void r4l_input_set_locked(int locked) {
    int nl = locked ? 1 : 0;
    if (nl != g_mouse_locked) {
        /* Le moteur Roblox dessine son propre curseur : on garde toujours le
         * curseur X11 masque sur la fenetre (y compris dans les menus). */
        if (g_x_dpy && g_xwin && g_empty_cursor && x_define_cursor) {
            x_define_cursor(g_x_dpy, g_xwin, g_empty_cursor);
        }
        if (g_x_dpy && g_x_flush) {
            g_x_flush(g_x_dpy);
        }
    }
    g_mouse_locked = nl;
}

/* Overlay X11 affichant le contenu du champ texte actif par-dessus la
 * surface GL (le moteur Roblox s'appuie normalement sur l'EditText Android
 * pour afficher la saisie, absent de notre runtime). */
static unsigned long g_overlay_win = 0;
static void *g_overlay_gc = NULL;
static void *g_xft_lib = NULL;
static int g_xft_tried = 0;
static int g_overlay_has_rect = 0;
static float g_overlay_x = 0, g_overlay_y = 0, g_overlay_w = 0, g_overlay_h = 0;
static float g_overlay_font_size = 16.0f;
static unsigned int g_overlay_color = 0xffffffffu;

/* Position et style du champ texte actif, fournis par NativeTextBoxInfo. */
void r4l_text_overlay_set_rect(float x, float y, float w, float h, float font_size, unsigned int color) {
    g_overlay_x = x; g_overlay_y = y; g_overlay_w = w; g_overlay_h = h;
    g_overlay_font_size = font_size > 4.0f ? font_size : 16.0f;
    g_overlay_color = color ? color : 0xffffffffu;
    g_overlay_has_rect = (w >= 8.0f && h >= 8.0f);
}

void r4l_text_overlay_update(const char *text) {
    if (!g_x_dpy || !g_xwin || !g_x11_lib) return;
    if (!text || !*text) {
        if (g_overlay_win) {
            typedef int (*XUnmapWindow_t)(void *, unsigned long);
            typedef int (*XFlush_t)(void *);
            XUnmapWindow_t unmap = (XUnmapWindow_t)dlsym(g_x11_lib, "XUnmapWindow");
            XFlush_t flush = (XFlush_t)dlsym(g_x11_lib, "XFlush");
            if (unmap) unmap(g_x_dpy, g_overlay_win);
            if (flush) flush(g_x_dpy);
        }
        return;
    }
    typedef unsigned long (*XCreateSimpleWindow_t)(void *, unsigned long, int, int, unsigned int, unsigned int,
                                                  unsigned int, unsigned long, unsigned long);
    typedef int (*XMapWindow_t)(void *, unsigned long);
    typedef int (*XRaiseWindow_t)(void *, unsigned long);
    typedef int (*XMoveResizeWindow_t)(void *, unsigned long, int, int, unsigned int, unsigned int);
    typedef int (*XClearWindow_t)(void *, unsigned long);
    typedef void *(*XCreateGC_t)(void *, unsigned long, unsigned long, void *);
    typedef int (*XSetForeground_t)(void *, void *, unsigned long);
    typedef int (*XFillRectangle_t)(void *, unsigned long, void *, int, int, unsigned int, unsigned int);
    typedef int (*XFlush_t)(void *);
    typedef int (*XDefaultScreen_t)(void *);
    typedef void *(*XDefaultVisual_t)(void *, int);
    typedef unsigned long (*XDefaultColormap_t)(void *, int);
    XCreateSimpleWindow_t o_create = (XCreateSimpleWindow_t)dlsym(g_x11_lib, "XCreateSimpleWindow");
    XMapWindow_t o_map = (XMapWindow_t)dlsym(g_x11_lib, "XMapWindow");
    XRaiseWindow_t o_raise = (XRaiseWindow_t)dlsym(g_x11_lib, "XRaiseWindow");
    XMoveResizeWindow_t o_move = (XMoveResizeWindow_t)dlsym(g_x11_lib, "XMoveResizeWindow");
    XClearWindow_t o_clear = (XClearWindow_t)dlsym(g_x11_lib, "XClearWindow");
    XCreateGC_t o_gc = (XCreateGC_t)dlsym(g_x11_lib, "XCreateGC");
    XSetForeground_t o_fg = (XSetForeground_t)dlsym(g_x11_lib, "XSetForeground");
    XFillRectangle_t o_fill = (XFillRectangle_t)dlsym(g_x11_lib, "XFillRectangle");
    XFlush_t o_flush = (XFlush_t)dlsym(g_x11_lib, "XFlush");
    XDefaultScreen_t o_screen = (XDefaultScreen_t)dlsym(g_x11_lib, "XDefaultScreen");
    XDefaultVisual_t o_visual = (XDefaultVisual_t)dlsym(g_x11_lib, "XDefaultVisual");
    XDefaultColormap_t o_cmap = (XDefaultColormap_t)dlsym(g_x11_lib, "XDefaultColormap");
    if (!o_create || !o_map || !o_raise || !o_move || !o_clear || !o_gc || !o_fg || !o_fill || !o_flush)
        return;
    r4l_gfx_get_size(NULL, NULL);
    int w = r4l_host_win_w, h = r4l_host_win_h;
    int ox, oy, ow, oh;
    int inline_rect = 0;
    if (g_overlay_has_rect && g_overlay_x >= 0.0f && g_overlay_y >= 0.0f &&
        g_overlay_x + g_overlay_w <= (float)w + 2.0f && g_overlay_y + g_overlay_h <= (float)h + 2.0f) {
        ox = (int)g_overlay_x; oy = (int)g_overlay_y;
        ow = (int)g_overlay_w; oh = (int)g_overlay_h;
        inline_rect = 1;
        /* Champ clair (barre de recherche) : le moteur fournit la geometrie
         * avant l'expansion du popup, qui s'etend vers la gauche. On decale
         * le texte vers la gauche (apres la loupe) pour un alignement correct. */
        unsigned int lc = g_overlay_color;
        unsigned int lum = ((lc >> 16) & 0xff) * 3 + ((lc >> 8) & 0xff) * 6 + (lc & 0xff);
        if (lum < 1200) {
            int shift = (int)(g_overlay_font_size * 4.75f);
            if (ox - shift >= 0) { ox -= shift; ow += shift; }
        }
    } else {
        ow = w - 40; if (ow < 240) ow = 240;
        if (ow > w) ow = w;
        oh = 38; ox = 20; oy = h - 58;
        if (oy < 0) oy = 0;
    }
    int newly_mapped = 0;
    if (!g_overlay_win) {
        g_overlay_win = o_create(g_x_dpy, g_xwin, ox, oy, (unsigned)ow, (unsigned)oh, 0, 0, 0);
        if (!g_overlay_win) return;
        newly_mapped = 1;
    }
    o_move(g_x_dpy, g_overlay_win, ox, oy, (unsigned)ow, (unsigned)oh);
    if (!g_overlay_gc) g_overlay_gc = o_gc(g_x_dpy, g_overlay_win, 0, NULL);
    /* Mapper avant de dessiner : sinon le premier dessin (1re lettre) est
     * efface par l'evenement Expose declenche par le map. */
    if (newly_mapped) {
        o_map(g_x_dpy, g_overlay_win);
        o_raise(g_x_dpy, g_overlay_win);
    }
    o_clear(g_x_dpy, g_overlay_win);
    if (g_overlay_gc) {
        unsigned int col = g_overlay_color;
        unsigned int luma = ((col >> 16) & 0xff) * 3 + ((col >> 8) & 0xff) * 6 + (col & 0xff);
        unsigned long bg = inline_rect ? ((luma < 1200) ? 0xedeef1 : 0x131419) : 0x000000;
        o_fg(g_x_dpy, g_overlay_gc, bg);
        o_fill(g_x_dpy, g_overlay_win, g_overlay_gc, 0, 0, (unsigned)ow, (unsigned)oh);
        if (!inline_rect) {
            o_fg(g_x_dpy, g_overlay_gc, 0xffffff);
            o_fill(g_x_dpy, g_overlay_win, g_overlay_gc, 0, 0, (unsigned)ow, 1);
            o_fill(g_x_dpy, g_overlay_win, g_overlay_gc, 0, oh - 1, (unsigned)ow, 1);
        }
    }
    /* Texte via Xft si disponible (UTF-8), charge a la demande. */
    if (!g_xft_tried) {
        g_xft_tried = 1;
        g_xft_lib = dlopen("libXft.so.2", RTLD_NOW | RTLD_GLOBAL);
    }
    if (g_xft_lib && o_screen && o_visual && o_cmap) {
        typedef void *(*XftFontOpenName_t)(void *, int, const char *);
        typedef void *(*XftDrawCreate_t)(void *, unsigned long, void *, unsigned long);
        typedef void (*XftDrawStringUtf8_t)(void *, const void *, void *, int, int,
                                            const unsigned char *, int);
        typedef void (*XftDrawDestroy_t)(void *);
        XftFontOpenName_t o_font = (XftFontOpenName_t)dlsym(g_xft_lib, "XftFontOpenName");
        XftDrawCreate_t o_draw = (XftDrawCreate_t)dlsym(g_xft_lib, "XftDrawCreate");
        XftDrawStringUtf8_t o_str = (XftDrawStringUtf8_t)dlsym(g_xft_lib, "XftDrawStringUtf8");
        XftDrawDestroy_t o_destroy = (XftDrawDestroy_t)dlsym(g_xft_lib, "XftDrawDestroy");
        if (o_font && o_draw && o_str) {
            int scr = o_screen(g_x_dpy);
            void *vis = o_visual(g_x_dpy, scr);
            unsigned long cmap = o_cmap(g_x_dpy, scr);
            char fname[96];
            int px = (int)(g_overlay_font_size + 0.5f);
            if (px < 9) px = 9;
            if (px > 72) px = 72;
            snprintf(fname, sizeof(fname), "DejaVu Sans:pixelsize=%d", px);
            void *font = o_font(g_x_dpy, scr, fname);
            if (!font) font = o_font(g_x_dpy, scr, "sans-10");
            void *xdraw = o_draw(g_x_dpy, g_overlay_win, vis, cmap);
            if (font && xdraw) {
                unsigned int col = g_overlay_color;
                unsigned short comp[4] = {
                    (unsigned short)(((col >> 16) & 0xff) * 257),
                    (unsigned short)(((col >> 8) & 0xff) * 257),
                    (unsigned short)((col & 0xff) * 257),
                    (unsigned short)(((col >> 24) & 0xff) * 257)
                };
                if (((col >> 24) & 0xff) == 0) comp[3] = 0xffff;
                unsigned char xcolor[64];
                memset(xcolor, 0, sizeof(xcolor));
                typedef int (*XftColorAllocValue_t)(void *, void *, unsigned long, const void *, void *);
                typedef void (*XftColorFree_t)(void *, void *, unsigned long, void *);
                XftColorAllocValue_t o_alloc = (XftColorAllocValue_t)dlsym(g_xft_lib, "XftColorAllocValue");
                XftColorFree_t o_free = (XftColorFree_t)dlsym(g_xft_lib, "XftColorFree");
                if (o_alloc && o_alloc(g_x_dpy, vis, cmap, comp, xcolor)) {
                    int len = (int)strlen(text);
                    int maxlen = inline_rect ? 180 : 180;
                    if (len > maxlen) {
                        text += len - maxlen;
                        len = maxlen;
                    }
                    int tx = inline_rect ? 3 : 12;
                    int ty = inline_rect ? (oh / 2 + px / 3) : 25;
                    o_str(xdraw, xcolor, font, tx, ty, (const unsigned char *)text, len);
                    if (o_free) o_free(g_x_dpy, vis, cmap, xcolor);
                }
                if (o_destroy) o_destroy(xdraw);
            }
        }
    }
    o_map(g_x_dpy, g_overlay_win);
    o_raise(g_x_dpy, g_overlay_win);
    o_flush(g_x_dpy);
}

void r4l_text_overlay_hide(void) {
    r4l_text_overlay_update("");
}

/* Relache cote moteur toutes les touches encore marquees enfoncees. */
static void release_pressed_keys(unsigned int *pressed_keys, R4lInputEvent *out, int *n, int max) {
    for (int d = 0; d < 256; d++) {
        if (!pressed_keys[d]) continue;
        if (d == 95) { pressed_keys[d] = 0; continue; } /* F11 avale */
        int32_t key = xkeycode_to_android((unsigned int)d);
        if (key == 0) { pressed_keys[d] = 0; continue; }
        if (*n >= max) return; /* reessaiera au prochain poll */
        pressed_keys[d] = 0;
        R4lInputEvent e;
        memset(&e, 0, sizeof(e));
        e.type = R4L_EV_KEY;
        e.i0 = 0;
        e.i1 = d - 8;
        e.i2 = key;
        e.i3 = 0;
        out[(*n)++] = e;
    }
}

/* Lecture des evenements X11 en attente et traduction en R4lInputEvent.
 * Retourne le nombre d'evenements ecrits (<= max). */
int r4l_input_poll(R4lInputEvent *out, int max) {
    if (g_gfx_state != 1 || !g_x_dpy || !g_xwin || !x_next_event || max <= 0) {
        return 0;
    }
    int n = 0;
    r4l_gfx_get_size(NULL, NULL);
    unsigned int win_w = (unsigned int)r4l_host_win_w;
    unsigned int win_h = (unsigned int)r4l_host_win_h;
    if (win_w == 0) win_w = 1280;
    if (win_h == 0) win_h = 720;
    static unsigned int pressed_keys[256];
    static unsigned long pressed_key_time[256];
    static unsigned long last_rel_t[256];
    static unsigned char last_rel_valid[256];
    static int have_mouse = 0;
    static float last_mx = 0.0f, last_my = 0.0f;
    static int focus_done = 0;
    static int was_locked = 0;
    int cx = (int)win_w / 2, cy = (int)win_h / 2;
    if (!focus_done) {
        /* Curseur X11 masque dans tous les modes (le curseur visible est
         * celui dessine par Roblox). */
        if (g_xwin && g_empty_cursor && x_define_cursor) {
            x_define_cursor(g_x_dpy, g_xwin, g_empty_cursor);
        }
        if (x_set_input_focus) {
            x_set_input_focus(g_x_dpy, g_xwin, 1, 0);
        }
        if (x_raise_window) {
            x_raise_window(g_x_dpy, g_xwin);
        }
        if (!g_pointer_grabbed && x_grab_pointer) {
            unsigned int mask = (1u << 2) | (1u << 3) | (1u << 6); /* ButtonPress|Release|PointerMotion */
            int gr = x_grab_pointer(g_x_dpy, g_xwin, 1, mask, 1, 1, g_xwin, 0, 0);
            if (gr == 0) g_pointer_grabbed = 1;
        }
        if (g_x_flush) {
            g_x_flush(g_x_dpy);
        }
        if (x_pending) {
            union { long l[32]; unsigned char b[256]; } tmp;
            while (x_pending(g_x_dpy) > 0 && x_next_event) {
                x_next_event(g_x_dpy, tmp.b);
            }
        }
        focus_done = 1;
        return 0;
    }

    /* Capture de la souris (regard 1ere personne / clic droit) : on garde le
     * pointeur centre dans la fenetre et on envoie des deltas relatifs.
     * En menu, le pointeur reste confine a la fenetre (XGrabPointer) et le
     * curseur X11 est masque : seul le curseur dessine par Roblox est visible. */
    if (g_mouse_locked && !was_locked) {
        if (!g_pointer_grabbed && x_grab_pointer) {
            unsigned int mask = (1u << 2) | (1u << 3) | (1u << 6);
            x_grab_pointer(g_x_dpy, g_xwin, 1, mask, 1, 1, g_xwin, 0, 0);
            g_pointer_grabbed = 1;
        }
        if (x_warp_pointer) {
            x_warp_pointer(g_x_dpy, 0, g_xwin, 0, 0, 0, 0, cx, cy);
        }
        if (g_x_flush) {
            g_x_flush(g_x_dpy);
        }
        have_mouse = 0;
        /* Ne pas effacer pressed_keys ici : sans envoi de KeyRelease au
         * moteur, une touche maintenue pendant le verrouillage souris
         * restait bloquee (Z qui continue d'avancer). L'etat clavier est
         * independant de la capture du pointeur. */
    } else if (!g_mouse_locked && was_locked) {
        /* On garde le pointeur confine a la fenetre : pas d'ungrab. */
        have_mouse = 0;
    }
    was_locked = g_mouse_locked;

    while (n < max && x_pending && x_pending(g_x_dpy) > 0) {
        union {
            long l[32];
            unsigned char b[256];
        } ev;
        memset(&ev, 0, sizeof(ev));
        x_next_event(g_x_dpy, ev.b);
        int type = (int)ev.l[0];
        if (type == 17) { /* DestroyNotify : fenetre detruite */
            g_window_closed = 1;
            continue;
        }
        if (type == 33) { /* ClientMessage : fermeture demandee par le WM */
            unsigned long atom = (unsigned long)ev.l[7];
            if (g_wm_delete_atom && atom == g_wm_delete_atom) {
                g_window_closed = 1;
                continue;
            }
        }
        if (type == 9) { /* FocusIn */
            if (!g_pointer_grabbed && x_grab_pointer) {
                unsigned int mask = (1u << 2) | (1u << 3) | (1u << 6);
                int gr = x_grab_pointer(g_x_dpy, g_xwin, 1, mask, 1, 1, g_xwin, 0, 0);
                if (gr == 0) g_pointer_grabbed = 1;
            }
            continue;
        }
        if (type == 10) { /* FocusOut */
            /* Perte de focus : on relache clavier et pointeur pour laisser
             * l'utilisateur utiliser les autres fenetres. */
            release_pressed_keys(pressed_keys, out, &n, max);
            if (g_pointer_grabbed && x_ungrab_pointer) {
                x_ungrab_pointer(g_x_dpy, 0);
                g_pointer_grabbed = 0;
            }
            continue;
        }
        if (type >= 2 && type <= 6) { /* Key/Button/Motion */
            /* Layout XKeyEvent/XButtonEvent/XMotionEvent (64-bit) :
             * time @56 (ulong= l[7]), x @64 (int, bas de l[8]),
             * y @68 (int, haut de l[8]), state @80 (uint, bas de l[10]),
             * keycode/button @84 (uint, haut de l[10]). */
            unsigned long t = (unsigned long)ev.l[7];
            int x = (int)(uint32_t)ev.l[8];
            int y = (int)(uint32_t)((unsigned long)ev.l[8] >> 32);
            unsigned int detail = (unsigned int)((unsigned long)ev.l[10] >> 32) & 0xff;
            /* Coordonnees en pixels de la fenetre courante : le moteur lit la
             * taille de surface via ANativeWindow (r4l_host_win_w/h) et attend
             * donc des coordonnees dans ce repere, pas dans un 1280x720 fixe
             * (sinon derive du curseur en plein ecran / apres redimensionnement). */
            float fx = (float)x;
            float fy = (float)y;
            if (type == 2 || type == 3) { /* KeyPress / KeyRelease */
                int is_press = (type == 2);
                if (!is_press) {
                    /* Auto-repeat X11 : KeyRelease immediatement suivie d'un
                     * KeyPress de la meme touche au meme timestamp. On absorbe
                     * la release et on ignore les repeats (touche deja enfoncee). */
                    if (x_peek_event && x_pending && x_pending(g_x_dpy) > 0) {
                        union { long l[32]; unsigned char b[256]; } nxt;
                        memset(&nxt, 0, sizeof(nxt));
                        x_peek_event(g_x_dpy, nxt.b);
                        int ntype = (int)nxt.l[0];
                        if (ntype == 2) {
                            unsigned long nt = (unsigned long)nxt.l[7];
                            unsigned int ndetail = (unsigned int)((unsigned long)nxt.l[10] >> 32) & 0xff;
                            if (nt == t && ndetail == detail) {
                                if (detail < 256) {
                                    last_rel_t[detail] = t;
                                    last_rel_valid[detail] = 1;
                                }
                                continue;
                            }
                        }
                    }
                }
                /* F11 (evdev 87, keycode X11 95) : bascule plein ecran,
                 * avale l'evenement pour ne pas l'envoyer au jeu. */
                if (detail == 95) {
                    if (is_press) {
                        if (pressed_keys[detail]) {
                            continue;
                        }
                        pressed_keys[detail] = 1;
                        set_fullscreen(!g_fullscreen);
                    } else {
                        pressed_keys[detail] = 0;
                    }
                    continue;
                }
                if (is_press && detail < 256) {
                    /* Press d'auto-repeat qui suit une KeyRelease au meme
                     * timestamp (meme si la release a ete traitee dans un
                     * poll precedent) : ne jamais le confondre avec un
                     * nouvel appui, sinon la touche reste bloquee. */
                    if (last_rel_valid[detail] && last_rel_t[detail] == t) {
                        last_rel_valid[detail] = 0;
                        continue;
                    }
                    last_rel_valid[detail] = 0;
                    if (pressed_keys[detail]) {
                        continue; /* repeat deja absorbe */
                    }
                    pressed_keys[detail] = 1;
                    pressed_key_time[detail] = t;
                } else if (!is_press && detail < 256) {
                    last_rel_t[detail] = t;
                    last_rel_valid[detail] = 1;
                    /* Toujours propager le KeyRelease, meme si le shim ne se
                     * croit pas enfonce (release perdue, resynchronisation) :
                     * un release sans press est sans effet cote moteur, mais
                     * un release oublie laisse la touche bloquee. */
                    pressed_keys[detail] = 0;
                }
                unsigned int xstate = (unsigned int)(uint32_t)ev.l[10];
                if (is_press) {
                    unsigned long ks_key = 0;
                    if (xkb_keycode_to_keysym) {
                        ks_key = xkb_keycode_to_keysym(g_x_dpy, detail, 0, 0);
                    }
                    int ctrl = (xstate & 0x4) != 0; /* ControlMask */
                    int shift = (xstate & 0x1) != 0; /* ShiftMask */
                    int is_v = (ks_key == 0x76 || ks_key == 0x56); /* v / V */
                    int is_insert = (ks_key == 0xff63); /* XK_Insert */
                    if ((ctrl && is_v) || (shift && is_insert)) {
                        /* Collage : ne pas envoyer la touche au moteur, le
                         * runtime Rust gere le texte via r4l_clipboard_get_text. */
                        g_paste_requested = 1;
                        continue;
                    }
                }
                if (is_press && x_lookup_string && g_text_len < (int)sizeof(g_text_queue) - 8) {
                    char tb[16];
                    unsigned long ks_txt = 0;
                    int tlen = x_lookup_string((void *)ev.b, tb, (int)sizeof(tb), &ks_txt, NULL);
                    for (int ti = 0; ti < tlen; ti++) {
                        unsigned char ch = (unsigned char)tb[ti];
                        if (ch >= 0x20 && ch != 0x7f) {
                            g_text_queue[g_text_len++] = (char)ch;
                        }
                    }
                }
                int32_t key = xkeycode_to_android(detail);
                if (key == 0 && xkb_keycode_to_keysym) {
                    unsigned long ks = xkb_keycode_to_keysym(g_x_dpy, detail, 0, 0);
                    key = xkey_to_android(ks);
                }
                if (key == 0) {
                    continue;
                }
                R4lInputEvent e;
                memset(&e, 0, sizeof(e));
                e.type = R4L_EV_KEY;
                e.i1 = (int32_t)detail - 8;
                e.i2 = key;
                e.i0 = is_press ? 1 : 0;
                e.i3 = 0;
                out[n++] = e;
            } else if (type == 4) { /* ButtonPress */
                if (detail == 4 || detail == 5) {
                    R4lInputEvent e;
                    memset(&e, 0, sizeof(e));
                    e.type = R4L_EV_WHEEL;
                    e.f0 = fx;
                    e.f1 = fy;
                    e.f2 = (detail == 4) ? 1.0f : -1.0f;
                    out[n++] = e;
                } else if (detail >= 1 && detail <= 3) {
                    R4lInputEvent e;
                    memset(&e, 0, sizeof(e));
                    e.type = R4L_EV_BUTTON;
                    e.i0 = 1;
                    /* X11: 1=gauche, 2=milieu, 3=droite.
                     * Java Android: actionButton-1 -> 0=primaire(gauche),
                     * 1=secondaire(droite), 3=tertiaire. */
                    e.i1 = (detail == 1) ? 0 : (detail == 3 ? 1 : 2);
                    e.f0 = fx;
                    e.f1 = fy;
                    out[n++] = e;
                    last_mx = fx;
                    last_my = fy;
                    have_mouse = 1;
                }
            } else if (type == 5) { /* ButtonRelease */
                if (detail >= 1 && detail <= 3) {
                    R4lInputEvent e;
                    memset(&e, 0, sizeof(e));
                    e.type = R4L_EV_BUTTON;
                    e.i0 = 0;
                    e.i1 = (detail == 1) ? 0 : (detail == 3 ? 1 : 2);
                    e.f0 = fx;
                    e.f1 = fy;
                    out[n++] = e;
                }
            } else if (type == 6) { /* MotionNotify */
                R4lInputEvent e;
                memset(&e, 0, sizeof(e));
                if (g_mouse_locked) {
                    float dxs = (float)(x - cx);
                    float dys = (float)(y - cy);
                    if (dxs == 0.0f && dys == 0.0f) {
                        continue;
                    }
                    if (x_warp_pointer) {
                        x_warp_pointer(g_x_dpy, 0, g_xwin, 0, 0, 0, 0, cx, cy);
                    }
                    e.type = R4L_EV_MOVE;
                    e.f0 = (float)cx;
                    e.f1 = (float)cy;
                    e.f2 = dxs;
                    e.f3 = dys;
                    last_mx = (float)cx;
                    last_my = (float)cy;
                    have_mouse = 1;
                    out[n++] = e;
                } else {
                    float dx = have_mouse ? fx - last_mx : 0.0f;
                    float dy = have_mouse ? fy - last_my : 0.0f;
                    if (have_mouse && dx == 0.0f && dy == 0.0f) {
                        continue;
                    }
                    last_mx = fx;
                    last_my = fy;
                    have_mouse = 1;
                    e.type = R4L_EV_MOVE;
                    e.f0 = fx;
                    e.f1 = fy;
                    e.f2 = dx;
                    e.f3 = dy;
                    out[n++] = e;
                }
            }
        }
    }
    /* Filet de securite : toutes les ~240 ms (pompe a 16 ms), verifier
     * l'etat physique reel du clavier X11 et relacher toute touche que le
     * shim croit encore enfoncee (KeyRelease perdue, focus, etc.). */
    static unsigned int poll_count = 0;
    if (x_query_keymap && (++poll_count % 15u) == 0) {
        char km[32];
        memset(km, 0, sizeof(km));
        if (x_query_keymap(g_x_dpy, km)) {
            for (int d = 0; d < 256 && n < max; d++) {
                if (!pressed_keys[d] || d == 95) continue;
                unsigned char bit = (unsigned char)(1u << (d & 7));
                if (((unsigned char)km[d >> 3] & bit) == 0) {
                    pressed_keys[d] = 0;
                    int32_t key = xkeycode_to_android((unsigned int)d);
                    if (key == 0) continue;
                    R4lInputEvent e;
                    memset(&e, 0, sizeof(e));
                    e.type = R4L_EV_KEY;
                    e.i0 = 0;
                    e.i1 = d - 8;
                    e.i2 = key;
                    e.i3 = 0;
                    out[n++] = e;
                }
            }
        }
    }
    return n;
}
