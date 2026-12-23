/* Sortie audio hote via ALSA (libasound.so.2 chargee par dlopen).
 * Implemente les points d'entree r4l_audio_init/write/close appeles par le
 * pont JNI org.fmod.AudioDevice (la classe Java AudioTrack est simulee). */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static void *g_alsa = NULL;
static void *g_pcm = NULL;
static unsigned int g_rate = 48000;
static unsigned int g_channels = 2;
static unsigned int g_bits = 16;
static int g_failed = 0;
static int g_warned = 0;

static int (*p_open)(void **, const char *, int, int) = NULL;
static int (*p_set_params)(void *, int, int, unsigned int, unsigned int, int, unsigned int) = NULL;
static long (*p_writei)(void *, const void *, unsigned long) = NULL;
static int (*p_recover)(void *, int, int) = NULL;
static int (*p_close)(void *) = NULL;
static const char *(*p_strerror)(int) = NULL;

static int load_alsa(void) {
    if (g_alsa) {
        return 1;
    }
    g_alsa = dlopen("libasound.so.2", RTLD_NOW | RTLD_GLOBAL);
    if (!g_alsa) {
        return 0;
    }
    p_open = (int (*)(void **, const char *, int, int))dlsym(g_alsa, "snd_pcm_open");
    p_set_params = (int (*)(void *, int, int, unsigned int, unsigned int, int, unsigned int))dlsym(g_alsa, "snd_pcm_set_params");
    p_writei = (long (*)(void *, const void *, unsigned long))dlsym(g_alsa, "snd_pcm_writei");
    p_recover = (int (*)(void *, int, int))dlsym(g_alsa, "snd_pcm_recover");
    p_close = (int (*)(void *))dlsym(g_alsa, "snd_pcm_close");
    p_strerror = (const char *(*)(int))dlsym(g_alsa, "snd_strerror");
    return p_open && p_set_params && p_writei && p_close;
}

static void close_pcm(void) {
    if (g_pcm && p_close) {
        p_close(g_pcm);
    }
    g_pcm = NULL;
}

int r4l_audio_init(unsigned int sample_rate, unsigned int channels, unsigned int bits) {
    if (g_pcm && sample_rate == g_rate && channels == g_channels && bits == g_bits) {
        return 0;
    }
    if (g_failed) {
        return -1;
    }
    if (!load_alsa()) {
        g_failed = 1;
        fprintf(stderr, "[r4l:audio] libasound.so.2 indisponible\n");
        return -1;
    }
    close_pcm();
    int r = p_open(&g_pcm, "default", 0 /* SND_PCM_STREAM_PLAYBACK */, 0);
    if (r < 0) {
        g_failed = 1;
        fprintf(stderr, "[r4l:audio] snd_pcm_open(default): %s\n", p_strerror ? p_strerror(r) : "?");
        return -1;
    }
    int fmt = 2; /* S16_LE */
    if (bits == 32) {
        fmt = 14; /* FLOAT_LE */
    } else if (bits == 8) {
        fmt = 1; /* U8 */
    } else if (bits == 24) {
        fmt = 32; /* S24_LE (32 bits containers) */
    }
    r = p_set_params(g_pcm, fmt, 3 /* RW_INTERLEAVED */, channels, sample_rate, 1, 100000);
    if (r < 0) {
        fprintf(stderr, "[r4l:audio] snd_pcm_set_params(%u Hz, %u ch, %u bits): %s\n", sample_rate, channels, bits,
                p_strerror ? p_strerror(r) : "?");
        close_pcm();
        g_failed = 1;
        return -1;
    }
    g_rate = sample_rate;
    g_channels = channels;
    g_bits = bits;
    fprintf(stderr, "[r4l:audio] sortie ALSA ouverte: %u Hz, %u canaux, %u bits\n", sample_rate, channels, bits);
    return 0;
}

int r4l_audio_write(const void *data, unsigned long len) {
    if (!g_pcm || !p_writei || !data || len == 0) {
        return -1;
    }
    unsigned long frame = (unsigned long)(g_channels * (g_bits / 8));
    if (frame == 0) {
        return -1;
    }
    unsigned long off = 0;
    while (off + frame <= len) {
        long n = p_writei(g_pcm, (const uint8_t *)data + off, (len - off) / frame);
        if (n < 0) {
            int r = p_recover ? p_recover(g_pcm, (int)n, 1) : n;
            if (r < 0) {
                if (!g_warned) {
                    g_warned = 1;
                    fprintf(stderr, "[r4l:audio] erreur d'ecriture ALSA: %d\n", (int)n);
                }
                return -1;
            }
            continue;
        }
        off += (unsigned long)n * frame;
    }
    return 0;
}

void r4l_audio_close(void) {
    close_pcm();
}
