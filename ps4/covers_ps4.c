/* Included by platform.c after hid_ps4.c and before media.c.
 * Asynchronous public HTTPS game cover fetcher & LRU decoder cache for PS4.
 * Zero account Authorization or Cookie headers are ever attached to cover requests. */
#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_STATIC
#define STBI_NO_STDIO
#define STBI_NO_THREAD_LOCALS
#define STBI_ONLY_JPEG
#define STBI_ONLY_PNG
#define STBI_ONLY_BMP
#define STBI_ONLY_GIF
#define STBI_ASSERT(x) ((void)0)
#include <stb/stb_image.h>

#define COVER_W 384
#define COVER_H 216
#define COVER_SLOTS 48
#define COVER_QUEUE 24
#define COVER_URL_MAX 512
#define COVER_MAX_BYTES (4 * 1024 * 1024)
#define COVER_RETRY_MS 90000u

typedef struct {
    char url[COVER_URL_MAX];
    uint32_t *pixels;
    int state; /* 0=empty, 1=pending, 2=ready, 3=failed */
    uint32_t used_tick;
} CoverSlot;

static CoverSlot cover_slots[COVER_SLOTS];
static char cover_q[COVER_QUEUE][COVER_URL_MAX];
static int cover_q_head = 0, cover_q_tail = 0, cover_q_count = 0;
static SDL_mutex *cover_guard = NULL;
static SDL_Thread *cover_thread = NULL;
static SDL_atomic_t cover_stop, cover_paused, cover_gen;
static int cover_rshift = 16, cover_gshift = 8, cover_bshift = 0;

int cover_version(void) {
    return SDL_AtomicGet(&cover_gen);
}

void cover_set_paused(int p) {
    SDL_AtomicSet(&cover_paused, p ? 1 : 0);
}

static int cover_find_slot_locked(const char *url) {
    for (int i = 0; i < COVER_SLOTS; i++) {
        if (cover_slots[i].state != 0 && strcmp(cover_slots[i].url, url) == 0) {
            return i;
        }
    }
    return -1;
}

static void cover_enqueue_locked(const char *url) {
    for (int i = 0; i < cover_q_count; i++) {
        int idx = (cover_q_head + i) % COVER_QUEUE;
        if (strcmp(cover_q[idx], url) == 0) return;
    }
    if (cover_q_count == COVER_QUEUE) {
        int old_slot = cover_find_slot_locked(cover_q[cover_q_head]);
        if (old_slot >= 0 && cover_slots[old_slot].state == 1) {
            cover_slots[old_slot].state = 0;
            cover_slots[old_slot].url[0] = 0;
        }
        cover_q_head = (cover_q_head + 1) % COVER_QUEUE;
        cover_q_count--;
    }
    strncpy(cover_q[cover_q_tail], url, COVER_URL_MAX - 1);
    cover_q[cover_q_tail][COVER_URL_MAX - 1] = 0;
    cover_q_tail = (cover_q_tail + 1) % COVER_QUEUE;
    cover_q_count++;
}

static int cover_download(const char *url, unsigned char *buf, int cap) {
    if (http < 0 || !url || strncmp(url, "https://", 8) != 0) return -1;
    int t = -1, c = -1, r = -1, code = 0, got = 0;
    t = sceHttpCreateTemplate(http, "Crownsoid-PS4/0.1.17", ORBIS_HTTP_VERSION_1_1, 0);
    if (t < 0) goto done;
    /* Safe to follow redirects because ZERO auth/cookie headers are attached. */
    if (sceHttpSetAutoRedirect(t, 1) < 0) goto done;
    sceHttpSetResolveTimeOut(t, 5000000);
    sceHttpSetConnectTimeOut(t, 6000000);
    sceHttpSetRecvTimeOut(t, 8000000);
    sceHttpSetSendTimeOut(t, 5000000);
    c = sceHttpCreateConnectionWithURL(t, url, 0);
    if (c < 0) goto done;
    r = sceHttpCreateRequestWithURL(c, ORBIS_METHOD_GET, url, 0);
    if (r < 0) goto done;
    if (sceHttpAddRequestHeader(r, "Accept", "image/jpeg, image/png", 0) < 0) goto done;
    if (sceHttpAddRequestHeader(r, "Accept-Encoding", "identity", 0) < 0) goto done;
    if (sceHttpSendRequest(r, NULL, 0) < 0 || sceHttpGetStatusCode(r, &code) < 0) goto done;
    if (code != 200) goto done;
    for (;;) {
        if (SDL_AtomicGet(&cover_stop)) { got = 0; goto done; }
        if (got >= cap) { got = 0; goto done; }
        int n = sceHttpReadData(r, buf + got, cap - got);
        if (n < 0) { got = 0; goto done; }
        if (n == 0) break;
        got += n;
    }
done:
    if (r >= 0) sceHttpDeleteRequest(r);
    if (c >= 0) sceHttpDeleteConnection(c);
    if (t >= 0) sceHttpDeleteTemplate(t);
    return got > 0 ? got : -1;
}

static uint32_t *cover_decode_scale(const unsigned char *raw, int len) {
    int sw = 0, sh = 0, comp = 0;
    if (!stbi_info_from_memory(raw, len, &sw, &sh, &comp)) return NULL;
    if (sw <= 0 || sh <= 0 || sw > 4096 || sh > 4096) return NULL;
    unsigned char *rgba = stbi_load_from_memory(raw, len, &sw, &sh, &comp, 4);
    if (!rgba) return NULL;

    uint32_t *dst = (uint32_t *)malloc((size_t)COVER_W * (size_t)COVER_H * sizeof(uint32_t));
    if (!dst) {
        stbi_image_free(rgba);
        return NULL;
    }

    /* Aspect-fill center-crop source rectangle into 16:9 COVER_W x COVER_H. */
    int64_t cw = sw, ch = sh;
    if ((int64_t)sw * COVER_H > (int64_t)sh * COVER_W) {
        cw = ((int64_t)sh * COVER_W) / COVER_H;
    } else {
        ch = ((int64_t)sw * COVER_H) / COVER_W;
    }
    if (cw < 1) cw = 1;
    if (ch < 1) ch = 1;
    int sx0 = (sw - (int)cw) / 2;
    int sy0 = (sh - (int)ch) / 2;

    int rs = cover_rshift, gs = cover_gshift, bs = cover_bshift;
    for (int dy = 0; dy < COVER_H; dy++) {
        int y_lo = sy0 + (int)(((int64_t)dy * ch) / COVER_H);
        int y_hi = sy0 + (int)(((int64_t)(dy + 1) * ch) / COVER_H);
        if (y_hi <= y_lo) y_hi = y_lo + 1;
        if (y_hi > sh) y_hi = sh;
        int y_mid = (y_lo + y_hi) >> 1;
        uint32_t *out = dst + dy * COVER_W;
        for (int dx = 0; dx < COVER_W; dx++) {
            int x_lo = sx0 + (int)(((int64_t)dx * cw) / COVER_W);
            int x_hi = sx0 + (int)(((int64_t)(dx + 1) * cw) / COVER_W);
            if (x_hi <= x_lo) x_hi = x_lo + 1;
            if (x_hi > sw) x_hi = sw;
            /* 2x2 box sample inside mapped cell for clean downscaling on PS4 CPU. */
            int x_mid = (x_lo + x_hi) >> 1;
            const unsigned char *p0 = rgba + ((size_t)y_lo * (size_t)sw + (size_t)x_lo) * 4u;
            const unsigned char *p1 = rgba + ((size_t)y_lo * (size_t)sw + (size_t)x_mid) * 4u;
            const unsigned char *p2 = rgba + ((size_t)y_mid * (size_t)sw + (size_t)x_lo) * 4u;
            const unsigned char *p3 = rgba + ((size_t)y_mid * (size_t)sw + (size_t)x_mid) * 4u;
            uint32_t rr = (uint32_t)(p0[0] + p1[0] + p2[0] + p3[0]) >> 2;
            uint32_t gg = (uint32_t)(p0[1] + p1[1] + p2[1] + p3[1]) >> 2;
            uint32_t bb = (uint32_t)(p0[2] + p1[2] + p2[2] + p3[2]) >> 2;
            out[dx] = 0xff000000u | (rr << rs) | (gg << gs) | (bb << bs);
        }
    }

    stbi_image_free(rgba);
    return dst;
}

static int cover_worker(void *unused) {
    (void)unused;
    unsigned char *raw = (unsigned char *)malloc(COVER_MAX_BYTES);
    if (!raw) return 0;

    while (!SDL_AtomicGet(&cover_stop)) {
        if (SDL_AtomicGet(&cover_paused)) {
            pause_ms(40);
            continue;
        }
        char url[COVER_URL_MAX];
        url[0] = 0;
        SDL_LockMutex(cover_guard);
        if (cover_q_count > 0) {
            strncpy(url, cover_q[cover_q_head], COVER_URL_MAX - 1);
            url[COVER_URL_MAX - 1] = 0;
            cover_q_head = (cover_q_head + 1) % COVER_QUEUE;
            cover_q_count--;
        }
        SDL_UnlockMutex(cover_guard);

        if (!url[0]) {
            pause_ms(25);
            continue;
        }

        uint32_t *px = NULL;
        int got = cover_download(url, raw, COVER_MAX_BYTES);
        if (got > 0 && !SDL_AtomicGet(&cover_stop)) {
            px = cover_decode_scale(raw, got);
        }

        SDL_LockMutex(cover_guard);
        int slot = cover_find_slot_locked(url);
        if (slot >= 0) {
            if (px) {
                free(cover_slots[slot].pixels);
                cover_slots[slot].pixels = px;
                px = NULL;
                cover_slots[slot].state = 2;
                cover_slots[slot].used_tick = ticks();
                SDL_AtomicAdd(&cover_gen, 1);
            } else {
                cover_slots[slot].state = 3;
                cover_slots[slot].used_tick = ticks();
            }
        }
        SDL_UnlockMutex(cover_guard);
        free(px);
    }

    free(raw);
    return 0;
}

static void cover_init(void) {
    if (surface && surface->format) {
        cover_rshift = surface->format->Rshift;
        cover_gshift = surface->format->Gshift;
        cover_bshift = surface->format->Bshift;
    }
    if (!cover_guard) cover_guard = SDL_CreateMutex();
    if (!cover_guard || cover_thread) return;
    SDL_AtomicSet(&cover_stop, 0);
    SDL_AtomicSet(&cover_paused, 0);
    SDL_AtomicSet(&cover_gen, 0);
    cover_thread = SDL_CreateThreadWithStackSize(cover_worker, "crown-covers", 512 * 1024, NULL);
    if (!cover_thread) cover_thread = SDL_CreateThread(cover_worker, "crown-covers", NULL);
}

static void cover_shutdown(void) {
    SDL_AtomicSet(&cover_stop, 1);
    if (cover_thread) {
        SDL_WaitThread(cover_thread, NULL);
        cover_thread = NULL;
    }
    for (int i = 0; i < COVER_SLOTS; i++) {
        free(cover_slots[i].pixels);
        cover_slots[i].pixels = NULL;
        cover_slots[i].state = 0;
        cover_slots[i].url[0] = 0;
    }
    cover_q_head = cover_q_tail = cover_q_count = 0;
    if (cover_guard) {
        SDL_DestroyMutex(cover_guard);
        cover_guard = NULL;
    }
}

int cover_draw(const char *url, int x, int y, int w, int h, int radius) {
    if (!surface || !cover_guard || !url || !*url || w <= 0 || h <= 0) return 0;
    if (strncmp(url, "https://", 8) != 0 || strlen(url) >= COVER_URL_MAX) return 0;

    int drawn = 0;
    uint32_t now = ticks();
    SDL_LockMutex(cover_guard);
    int slot = cover_find_slot_locked(url);
    if (slot >= 0) {
        if (cover_slots[slot].state == 2 && cover_slots[slot].pixels) {
            cover_slots[slot].used_tick = now;
            const uint32_t *src = cover_slots[slot].pixels;
            int64_t cw = COVER_W, ch = COVER_H;
            if ((int64_t)COVER_W * h > (int64_t)COVER_H * w) {
                cw = ((int64_t)COVER_H * w) / h;
            } else {
                ch = ((int64_t)COVER_W * h) / w;
            }
            if (cw < 1) cw = 1;
            if (ch < 1) ch = 1;
            int sx0 = (COVER_W - (int)cw) / 2;
            int sy0 = (COVER_H - (int)ch) / 2;

            if (radius < 0) radius = 0;
            if (radius > w / 2) radius = w / 2;
            if (radius > h / 2) radius = h / 2;
            int r2 = radius * radius;
            int y0 = y < 0 ? 0 : y;
            int y1 = (y + h) > surface->h ? surface->h : (y + h);
            int x0 = x < 0 ? 0 : x;
            int x1 = (x + w) > surface->w ? surface->w : (x + w);

            for (int py = y0; py < y1; py++) {
                int ry = py - y;
                int sy = sy0 + (int)(((int64_t)ry * ch) / h);
                if (sy >= COVER_H) sy = COVER_H - 1;
                const uint32_t *sline = src + sy * COVER_W;
                uint32_t *dline = (uint32_t *)((uint8_t *)surface->pixels + py * surface->pitch);
                int cy = -1;
                if (ry < radius) cy = radius - 1 - ry;
                else if (ry >= h - radius) cy = ry - (h - radius);
                if (cy < 0) {
                    for (int px = x0; px < x1; px++) {
                        int rx = px - x;
                        int sx = sx0 + (int)(((int64_t)rx * cw) / w);
                        if (sx >= COVER_W) sx = COVER_W - 1;
                        dline[px] = sline[sx];
                    }
                } else {
                    int cy2 = cy * cy;
                    for (int px = x0; px < x1; px++) {
                        int rx = px - x;
                        int cx = -1;
                        if (rx < radius) cx = radius - 1 - rx;
                        else if (rx >= w - radius) cx = rx - (w - radius);
                        if (cx < 0 || cx * cx + cy2 <= r2) {
                            int sx = sx0 + (int)(((int64_t)rx * cw) / w);
                            if (sx >= COVER_W) sx = COVER_W - 1;
                            dline[px] = sline[sx];
                        }
                    }
                }
            }
            drawn = 1;
        } else if (cover_slots[slot].state == 3 && (uint32_t)(now - cover_slots[slot].used_tick) >= COVER_RETRY_MS) {
            cover_slots[slot].state = 1;
            cover_slots[slot].used_tick = now;
            cover_enqueue_locked(url);
        }
    } else {
        int pick = -1;
        for (int i = 0; i < COVER_SLOTS; i++) {
            if (cover_slots[i].state == 0) { pick = i; break; }
        }
        if (pick < 0) {
            uint32_t oldest = 0xffffffffu;
            for (int i = 0; i < COVER_SLOTS; i++) {
                if (cover_slots[i].state == 1) continue;
                uint32_t age = (uint32_t)(now - cover_slots[i].used_tick);
                if (pick < 0 || age > oldest) {
                    oldest = age;
                    pick = i;
                }
            }
        }
        if (pick >= 0) {
            free(cover_slots[pick].pixels);
            cover_slots[pick].pixels = NULL;
            strncpy(cover_slots[pick].url, url, COVER_URL_MAX - 1);
            cover_slots[pick].url[COVER_URL_MAX - 1] = 0;
            cover_slots[pick].state = 1;
            cover_slots[pick].used_tick = now;
            cover_enqueue_locked(url);
        }
    }
    SDL_UnlockMutex(cover_guard);
    return drawn;
}
