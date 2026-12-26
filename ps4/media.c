// Included by platform.c. SDL surfaces and presentation stay on the main thread.
// Dedicated ps4-decode thread tries PS4 Videodec2 HW decoder first (when dec_mode==1),
// automatically falling back to OpenH264 SW decoder with fused SSE2 1920x1080 scaling.
#include <orbis/Pad.h>

extern void play_run(void *);
extern void *h264_open(int threads);
extern int h264_decode_into(void *handle, const unsigned char *annexb, int len,
                            uint32_t *dst_rgb, int dst_w, int dst_h,
                            int *out_src_w, int *out_src_h,
                            int rshift, int gshift, int bshift);
extern void h264_close(void *handle);

extern void *ps4_hwdec_open(int high_res);
extern int ps4_hwdec_decode(void *handle, const unsigned char *annexb, int len,
                            uint32_t *dst_rgb, int dst_w, int dst_h,
                            int *out_src_w, int *out_src_h,
                            int rshift, int gshift, int bshift);
extern void ps4_hwdec_close(void *handle);

static SDL_mutex *guard;
static SDL_mutex *audio_guard;
static SDL_Thread *player;
static SDL_Thread *decoder_thread;
static SDL_atomic_t finished, leave, decode_exit, pli_needed;
static SDL_atomic_t decoded_frames, active_dec; /* 0=none, 1=HW Videodec2, 2=SW OpenH264 */
static SDL_atomic_t hud_fps, hud_kbps, hud_loss, hud_src_w, hud_src_h;
static SDL_atomic_t cfg_deadzone, cfg_rumble;
static SDL_atomic_t cur_stream_mode, cur_mouse_x, cur_mouse_y;
static int req_hwdec = 1; /* 0=SW OpenH264, 1=HW Videodec2 (720p), 2=HW Videodec2 (1080p pipe=2) */
static void *context;
static char notice[512];
static char toast_msg[128];
static uint32_t toast_until = 0;
static unsigned char controls[13], keys[128];
static int nkeys;
static char paste_buf[512];
static int paste_len = 0;
static SDL_AudioDeviceID sound;
static int sound_init_tried = 0;

void media_rumble(int large_motor, int small_motor) {
    int h = scePadGetHandle(uid, ORBIS_PAD_PORT_TYPE_STANDARD, 0);
    if (h < 0) return;
    if (SDL_AtomicGet(&cfg_rumble) == 0) {
        large_motor = 0;
        small_motor = 0;
    }
    if (large_motor < 0) large_motor = 0;
    if (large_motor > 255) large_motor = 255;
    if (small_motor < 0) small_motor = 0;
    if (small_motor > 255) small_motor = 255;
    OrbisPadVibeParam vp;
    vp.lgMotor = (uint8_t)large_motor;
    vp.smMotor = (uint8_t)small_motor;
    scePadSetVibration(h, &vp);
}

void media_set_input_opts(int deadzone, int rumble_on) {
    if (deadzone < 4) deadzone = 4;
    if (deadzone > 44) deadzone = 44;
    SDL_AtomicSet(&cfg_deadzone, deadzone);
    SDL_AtomicSet(&cfg_rumble, rumble_on ? 1 : 0);
    if (!rumble_on) media_rumble(0, 0);
}

void media_set_cursor(int nx_milli, int ny_milli) {
    if (nx_milli < 0) nx_milli = 0;
    if (nx_milli > 1000) nx_milli = 1000;
    if (ny_milli < 0) ny_milli = 0;
    if (ny_milli > 1000) ny_milli = 1000;
    SDL_AtomicSet(&cur_mouse_x, nx_milli);
    SDL_AtomicSet(&cur_mouse_y, ny_milli);
}

void media_toast(const char *s, int len, int duration_ms) {
    if (!guard || !s || len <= 0) return;
    if (len >= (int)sizeof(toast_msg)) len = (int)sizeof(toast_msg) - 1;
    if (duration_ms <= 0) duration_ms = 2200;
    SDL_LockMutex(guard);
    memcpy(toast_msg, s, (size_t)len);
    toast_msg[len] = 0;
    toast_until = ticks() + (uint32_t)duration_ms;
    SDL_UnlockMutex(guard);
}

static void ensure_audio_open(void) {
    if (sound) {
        SDL_PauseAudioDevice(sound, 0);
        return;
    }
    if (sound_init_tried) return;
    sound_init_tried = 1;
    if (SDL_WasInit(SDL_INIT_AUDIO) == 0) SDL_InitSubSystem(SDL_INIT_AUDIO);
    SDL_AudioSpec wanted = {0};
    wanted.freq = 48000;
    wanted.format = AUDIO_S16LSB;
    wanted.channels = 2;
    wanted.samples = 512;
    sound = SDL_OpenAudioDevice(NULL, 0, &wanted, NULL, 0);
    if (sound) SDL_PauseAudioDevice(sound, 0);
}

// Surface pixel layout captured on main thread before starting decode worker.
static int surf_rshift, surf_gshift, surf_bshift;
static int surf_w, surf_h;

// 1-slot latest Annex-B access unit queue (prevents latency buildup).
static unsigned char *pending_nal;
static int pending_len, pending_cap;

// Double-buffered pre-allocated dst_w x dst_h RGB32 buffers (zero per-frame alloc/blit!).
static uint32_t *frame_buf[2];
static int frame_cap_px[2];
static int frame_read_idx = -1;
static int frame_ready = 0;
static int frame_decode_idx = 0;
static int has_decoded_frame = 0;
static uint32_t stream_started_tick = 0;

static int ensure_frame_buf(int idx, int px_count) {
    if (px_count <= frame_cap_px[idx] && frame_buf[idx]) return 1;
    uint32_t *next = (uint32_t *)realloc(frame_buf[idx], (size_t)px_count * sizeof(uint32_t));
    if (!next) return 0;
    frame_buf[idx] = next;
    frame_cap_px[idx] = px_count;
    return 1;
}

static int decode_entry(void *unused) {
    (void)unused;
    int dst_w = surf_w > 0 ? surf_w : 1920;
    int dst_h = surf_h > 0 ? surf_h : 1080;
    int px_count = dst_w * dst_h;
    int use_hw = (req_hwdec >= 1);
    int high_res = (req_hwdec >= 2);
    int dec_inited = 0;
    void *hw = NULL;
    void *sw = NULL;
    int hw_failures = 0, hw_empty = 0;

    unsigned char *local = NULL;
    int local_cap = 0;

    while (!SDL_AtomicGet(&decode_exit)) {
        int len = 0;
        SDL_LockMutex(guard);
        if (pending_len > 0 && pending_nal) {
            len = pending_len;
            if (len > local_cap) {
                unsigned char *next = (unsigned char *)realloc(local, (size_t)len);
                if (next) { local = next; local_cap = len; }
                else { len = 0; }
            }
            if (len > 0) memcpy(local, pending_nal, (size_t)len);
            pending_len = 0;
        }
        SDL_UnlockMutex(guard);

        if (len <= 0) {
            pause_ms(4);
            continue;
        }

        if (!dec_inited) {
            dec_inited = 1;
            if (use_hw) hw = ps4_hwdec_open(high_res);
            if (hw) {
                SDL_AtomicSet(&active_dec, 1);
            } else {
                sw = h264_open(1);
                SDL_AtomicSet(&active_dec, sw ? 2 : 0);
                if (!sw) {
                    SDL_AtomicSet(&pli_needed, 1);
                    break;
                }
            }
            SDL_LockMutex(guard);
            ensure_frame_buf(0, px_count);
            ensure_frame_buf(1, px_count);
            SDL_UnlockMutex(guard);
        }

        SDL_LockMutex(guard);
        // Keep the last completed picture available until a replacement is ready.
        // If both buffers are occupied, reclaim only the one not being displayed.
        int widx = frame_read_idx >= 0 ? 1 - frame_read_idx : 1 - frame_decode_idx;
        if (frame_ready && frame_decode_idx == widx) frame_ready = 0;
        if (!ensure_frame_buf(widx, px_count)) {
            SDL_UnlockMutex(guard);
            continue;
        }
        uint32_t *target_px = frame_buf[widx];
        SDL_UnlockMutex(guard);

        int sw_src = 0, sh_src = 0, rc = 0;
        if (hw) {
            rc = ps4_hwdec_decode(hw, local, len, target_px, dst_w, dst_h,
                                  &sw_src, &sh_src, surf_rshift, surf_gshift, surf_bshift);
            // Videodec2 can accept input without ever emitting a displayable frame.
            // Allow normal reorder latency, then request a fresh keyframe for SW.
            if (rc == 1) hw_empty = 0;
            if (rc < 0 || (rc == 0 && ++hw_empty >= 45)) {
                hw_failures++;
                if (hw_failures >= 5 || hw_empty >= 45) {
                    /* Seamless automatic fallback to OpenH264 SW decoder. */
                    ps4_hwdec_close(hw);
                    hw = NULL;
                    sw = h264_open(1);
                    SDL_AtomicSet(&active_dec, sw ? 2 : 0);
                    SDL_AtomicSet(&pli_needed, 1);
                    if (!sw) break;
                    continue;
                }
                SDL_AtomicSet(&pli_needed, 1);
                continue;
            }
            if (rc == 1) hw_failures = 0;
        } else if (sw) {
            rc = h264_decode_into(sw, local, len, target_px, dst_w, dst_h,
                                  &sw_src, &sh_src, surf_rshift, surf_gshift, surf_bshift);
            if (rc < 0) {
                SDL_AtomicSet(&pli_needed, 1);
                continue;
            }
        }

        if (rc == 1) {
            if (sw_src > 0 && sh_src > 0) {
                SDL_AtomicSet(&hud_src_w, sw_src);
                SDL_AtomicSet(&hud_src_h, sh_src);
            }
            SDL_LockMutex(guard);
            SDL_AtomicAdd(&decoded_frames, 1);
            frame_decode_idx = widx;
            frame_ready = 1;
            has_decoded_frame = 1;
            if (stream_started_tick == 0) stream_started_tick = ticks();
            SDL_UnlockMutex(guard);
        }
    }

    free(local);
    if (hw) ps4_hwdec_close(hw);
    if (sw) h264_close(sw);
    return 0;
}

static int play_entry(void *p) {
    play_run(p);
    media_rumble(0, 0);
    if (audio_guard) {
        SDL_LockMutex(audio_guard);
        if (sound) {
            SDL_PauseAudioDevice(sound, 1);
            SDL_ClearQueuedAudio(sound);
        }
        SDL_UnlockMutex(audio_guard);
    }
    SDL_AtomicSet(&finished, 1);
    return 0;
}

static SDL_Thread *create_ps4_thread(SDL_ThreadFunction fn, const char *name, void *data) {
    SDL_Thread *t = SDL_CreateThreadWithStackSize(fn, name, 1024 * 1024, data);
    if (!t) t = SDL_CreateThreadWithStackSize(fn, name, 512 * 1024, data);
    if (!t) t = SDL_CreateThread(fn, name, data);
    return t;
}

int play_start(void *p, int hwdec) {
    if (!guard) guard = SDL_CreateMutex();
    if (!audio_guard) audio_guard = SDL_CreateMutex();
    if (!guard || !audio_guard) return -1;
    if (player) return -2;

    surf_rshift = surface->format->Rshift;
    surf_gshift = surface->format->Gshift;
    surf_bshift = surface->format->Bshift;
    surf_w = surface->w;
    surf_h = surface->h;
    req_hwdec = hwdec >= 2 ? 2 : (hwdec == 1 ? 1 : 0);
    if (SDL_AtomicGet(&cfg_deadzone) == 0) SDL_AtomicSet(&cfg_deadzone, 14);
    SDL_AtomicSet(&cur_stream_mode, 1);
    SDL_AtomicSet(&cur_mouse_x, 500);
    SDL_AtomicSet(&cur_mouse_y, 500);
    media_rumble(0, 0);

    // Initialize SDL audio strictly on the main thread before spawning workers.
    SDL_LockMutex(audio_guard);
    if (hwdec >= 0) ensure_audio_open();
    if (sound) {
        SDL_ClearQueuedAudio(sound);
        SDL_PauseAudioDevice(sound, hwdec >= 0 ? 0 : 1);
    }
    SDL_UnlockMutex(audio_guard);

    SDL_LockMutex(guard);
    memset(controls, 0, sizeof(controls));
    nkeys = 0;
    paste_len = 0;
    notice[0] = 0;
    toast_msg[0] = 0;
    toast_until = 0;
    pending_len = 0;
    frame_ready = 0;
    frame_read_idx = -1;
    has_decoded_frame = 0;
    stream_started_tick = 0;
    if (hwdec >= 0) {
        int px_count = (surf_w > 0 ? surf_w : 1920) * (surf_h > 0 ? surf_h : 1080);
        ensure_frame_buf(0, px_count);
        ensure_frame_buf(1, px_count);
    }
    SDL_UnlockMutex(guard);
    hid_reset_stream_state();
    SDL_AtomicSet(&leave, 0);
    SDL_AtomicSet(&finished, 0);
    SDL_AtomicSet(&decode_exit, 0);
    SDL_AtomicSet(&pli_needed, 0);
    SDL_AtomicSet(&decoded_frames, 0);
    SDL_AtomicSet(&active_dec, 0);
    SDL_AtomicSet(&hud_fps, 0);
    SDL_AtomicSet(&hud_kbps, 0);
    SDL_AtomicSet(&hud_loss, 0);

    decoder_thread = hwdec < 0 ? NULL : create_ps4_thread(decode_entry, "ps4-decode", NULL);
    if (!decoder_thread && hwdec >= 0) return -4;
    context = p;
    player = create_ps4_thread(play_entry, "ps4-stream", p);
    if (!player) {
        SDL_AtomicSet(&decode_exit, 1);
        if (decoder_thread) {
            SDL_WaitThread(decoder_thread, NULL);
            decoder_thread = NULL;
        }
        return -3;
    }
    return 1;
}

void play_stop(int end) {
    SDL_AtomicSet(&leave, end ? 2 : 1);
    if (!end) net_abort_active();
}

void play_clear_stop(void) { SDL_AtomicSet(&leave, 0); }

int play_stopping(void) { return SDL_AtomicGet(&leave); }

void *play_poll(void) {
    if (!player) return NULL;
    if (!SDL_AtomicGet(&finished)) return NULL;

    SDL_WaitThread(player, NULL);
    player = NULL;
    SDL_AtomicSet(&decode_exit, 1);
    if (decoder_thread) {
        SDL_WaitThread(decoder_thread, NULL);
        decoder_thread = NULL;
    }
    if (audio_guard) {
        SDL_LockMutex(audio_guard);
        if (sound) {
            SDL_PauseAudioDevice(sound, 1);
            SDL_ClearQueuedAudio(sound);
        }
        SDL_UnlockMutex(audio_guard);
    }
    media_rumble(0, 0);
    SDL_LockMutex(guard);
    pending_len = 0;
    frame_ready = 0;
    frame_read_idx = -1;
    has_decoded_frame = 0;
    stream_started_tick = 0;
    nkeys = 0;
    paste_len = 0;
    toast_msg[0] = 0;
    toast_until = 0;
    SDL_UnlockMutex(guard);
    hid_reset_stream_state();
    return context;
}

void play_note(const char *s, int n) {
    if (!guard) return;
    SDL_LockMutex(guard);
    if (n >= 0 && n < (int)sizeof(notice)) {
        memcpy(notice, s, (size_t)n);
        notice[n] = 0;
    }
    SDL_UnlockMutex(guard);
}

int play_message(char *s) {
    if (!guard) return 0;
    SDL_LockMutex(guard);
    int n = (int)strlen(notice);
    memcpy(s, notice, (size_t)n);
    notice[0] = 0;
    SDL_UnlockMutex(guard);
    return n;
}

int media_video_h264(const unsigned char *annexb, int len) {
    if (!guard || !annexb || len <= 0 || len > 4 * 1024 * 1024) return 0;
    SDL_LockMutex(guard);
    if (pending_len > 0) SDL_AtomicSet(&pli_needed, 1);
    if (len > pending_cap) {
        unsigned char *next = (unsigned char *)realloc(pending_nal, (size_t)len);
        if (!next) { SDL_UnlockMutex(guard); return 0; }
        pending_nal = next;
        pending_cap = len;
    }
    memcpy(pending_nal, annexb, (size_t)len);
    pending_len = len;
    SDL_UnlockMutex(guard);
    return 1;
}

int media_need_pli(void) { return SDL_AtomicSet(&pli_needed, 0); }

void media_set_stats(int fps, int kbps, int loss_pct) {
    SDL_AtomicSet(&hud_fps, fps);
    SDL_AtomicSet(&hud_kbps, kbps);
    SDL_AtomicSet(&hud_loss, loss_pct);
}

int media_decoded_count(void) { return SDL_AtomicGet(&decoded_frames); }
int media_active_decoder(void) { return SDL_AtomicGet(&active_dec); }

void media_audio(const unsigned char *p, int n) {
    if (!audio_guard || !p || n <= 0 || n > 48000 || n % 4 != 0) return;
    SDL_LockMutex(audio_guard);
    if (sound) {
        if (SDL_GetQueuedAudioSize(sound) > 24000) SDL_ClearQueuedAudio(sound);
        SDL_QueueAudio(sound, p, (Uint32)n);
    }
    SDL_UnlockMutex(audio_guard);
}

static void hud_text(int x, int y, int size, int bold, int max_w, uint32_t color, const char *s) {
    uint32_t cps[96];
    int len = 0;
    for (const unsigned char *p = (const unsigned char *)s; *p && len < 95; ) {
        uint32_t cp = *p++;
        if ((cp & 0xE0u) == 0xC0u && p[0]) {
            cp = ((cp & 0x1Fu) << 6) | (p[0] & 0x3Fu);
            p++;
        } else if ((cp & 0xF0u) == 0xE0u && p[0] && p[1]) {
            cp = ((cp & 0x0Fu) << 12) | ((p[0] & 0x3Fu) << 6) | (p[1] & 0x3Fu);
            p += 2;
        }
        cps[len++] = cp;
    }
    text_run(x, y, size, bold, max_w, color, cps, len);
}

static void draw_hud_overlay(void) {
    int dec = SDL_AtomicGet(&active_dec);
    int fps = SDL_AtomicGet(&hud_fps);
    int kbps = SDL_AtomicGet(&hud_kbps);
    int loss = SDL_AtomicGet(&hud_loss);
    int sw = SDL_AtomicGet(&hud_src_w);
    int sh = SDL_AtomicGet(&hud_src_h);
    int decoded = SDL_AtomicGet(&decoded_frames);
    if (sw <= 0 || sh <= 0) { sw = 1280; sh = 720; }
    uint32_t elapsed_s = stream_started_tick ? (uint32_t)(ticks() - stream_started_tick) / 1000u : 0u;
    uint32_t mm = elapsed_s / 60u, ss = elapsed_s % 60u;

    const int x = 28, y = 28, w = 488, h = 236;
    const uint32_t MINT = 0x65efd1, BLUE = 0x62b0ff, AMBER = 0xffce6c, RED = 0xff6b6b;
    const uint32_t FG = 0xf2f6ff, DIM = 0x9ab0c9, MUTED = 0x647892;
    uint32_t accent = loss > 5 ? RED : ((loss > 2 || (fps > 0 && fps < 45)) ? AMBER : MINT);
    rrect(x, y, w, h, 16, 0x0b121c, 224);
    rrect_border(x, y, w, h, 16, accent == MINT ? 0x26384d : accent, 235);

    /* Header */
    circle_fill(x + 24, y + 24, 5, accent, 255);
    char hdr[80];
    snprintf(hdr, sizeof(hdr), "%02u:%02u  •  %dx%d  •  H.264  •  %s",
             mm, ss, sw, sh, dec == 1 ? "HW" : (dec == 2 ? "SW" : "--"));
    hud_text(x + 40, y + 14, 19, 1, w - 58, FG, hdr);
    rect(x + 18, y + 46, w - 36, 1, 0x1e2c3e);

    /* Dual big KPIs */
    char fps_num[16], mbps_num[16];
    snprintf(fps_num, sizeof(fps_num), "%d", fps);
    snprintf(mbps_num, sizeof(mbps_num), "%d.%d", kbps / 1000, (kbps % 1000) / 100);
    hud_text(x + 20, y + 58, 38, 1, 110, accent, fps_num);
    hud_text(x + 92, y + 73, 18, 0, 70, DIM, "FPS");
    hud_text(x + 252, y + 58, 38, 1, 130, BLUE, mbps_num);
    hud_text(x + 364, y + 73, 18, 0, 80, DIM, "Mbps");

    int bar_w = 204;
    int fps_fill = fps > 60 ? bar_w : (fps < 0 ? 0 : (fps * bar_w) / 60);
    int bps_fill = kbps > 35000 ? bar_w : (kbps < 0 ? 0 : (kbps * bar_w) / 35000);
    rrect(x + 20, y + 104, bar_w, 5, 2, 0x1a2838, 255);
    if (fps_fill > 2) rrect(x + 20, y + 104, fps_fill, 5, 2, accent, 255);
    rrect(x + 252, y + 104, bar_w, 5, 2, 0x1a2838, 255);
    if (bps_fill > 2) rrect(x + 252, y + 104, bps_fill, 5, 2, BLUE, 255);

    /* Metric rows */
    char val_loss[24], val_dec[24];
    snprintf(val_loss, sizeof(val_loss), "%%%d", loss);
    snprintf(val_dec, sizeof(val_dec), "%d", decoded);
    const char *dec_lbl = dec == 1 ? "Videodec2 HW" : (dec == 2 ? "OpenH264 + SSE2" : "--");

    hud_text(x + 20, y + 124, 18, 0, 180, DIM, "Çözücü");
    hud_text(x + 252, y + 124, 18, 1, 210, FG, dec_lbl);
    hud_text(x + 20, y + 150, 18, 0, 180, DIM, "Paket kaybı");
    hud_text(x + 252, y + 150, 18, 1, 210, loss > 5 ? RED : (loss > 2 ? AMBER : FG), val_loss);
    hud_text(x + 20, y + 176, 18, 0, 180, DIM, "Çözülen kare");
    hud_text(x + 252, y + 176, 18, 1, 210, FG, val_dec);

    /* Footer */
    rect(x + 18, y + 203, w - 36, 1, 0x1e2c3e);
    hud_text(x + 20, y + 211, 15, 0, w - 40, MUTED, "OPTIONS basılı: Menü • OPTIONS+L1: Panel • L3+R3: Fare");
}

static void draw_hud_single_line(void) {
    int dec = SDL_AtomicGet(&active_dec);
    int fps = SDL_AtomicGet(&hud_fps);
    int kbps = SDL_AtomicGet(&hud_kbps);
    int loss = SDL_AtomicGet(&hud_loss);
    int sw = SDL_AtomicGet(&hud_src_w);
    int sh = SDL_AtomicGet(&hud_src_h);
    if (sw <= 0 || sh <= 0) { sw = 1280; sh = 720; }
    uint32_t elapsed_s = stream_started_tick ? (uint32_t)(ticks() - stream_started_tick) / 1000u : 0u;
    uint32_t mm = elapsed_s / 60u, ss = elapsed_s % 60u;
    uint32_t accent = loss > 5 ? 0xff6b6b : ((loss > 2 || (fps > 0 && fps < 45)) ? 0xffce6c : 0x65efd1);
    char line[144];
    snprintf(line, sizeof(line), "%02u:%02u • %dx%d • H.264 %s • %d FPS • %d.%d Mbps • %%%d",
             mm, ss, sw, sh, dec == 1 ? "HW" : (dec == 2 ? "SW" : "--"),
             fps, kbps / 1000, (kbps % 1000) / 100, loss);
    const int x = 28, y = 24, w = 720, h = 44;
    rrect(x, y, w, h, 14, 0x0b121c, 212);
    rrect_border(x, y, w, h, 14, accent == 0x65efd1 ? 0x26384d : accent, 224);
    circle_fill(x + 20, y + 22, 5, accent, 255);
    hud_text(x + 36, y + 12, 19, 1, w - 50, 0xf2f6ff, line);
}

static void draw_mouse_mode_overlay(void) {
    if (SDL_AtomicGet(&cur_stream_mode) != 2) return;
    int bw = 620, bh = 42;
    int bx = surface->w - bw - 28;
    int by = 24;
    rrect(bx, by, bw, bh, 14, 0x0b121c, 224);
    rrect_border(bx, by, bw, bh, 14, 0x65efd1, 230);
    circle_fill(bx + 20, by + 21, 5, 0x65efd1, 255);
    hud_text(bx + 36, by + 11, 17, 1, bw - 48, 0xf2f6ff, "FARE • X/R2: Sol • O/L2: Sağ • Sağ/D-pad: Scroll • L3+R3: Pad");

    int cx = (SDL_AtomicGet(&cur_mouse_x) * surface->w) / 1000;
    int cy = (SDL_AtomicGet(&cur_mouse_y) * surface->h) / 1000;
    circle_fill(cx, cy, 9, 0x080d14, 220);
    circle_fill(cx, cy, 6, 0x65efd1, 255);
    circle_fill(cx, cy, 3, 0xf2f6ff, 255);
}

static void draw_toast_overlay(void) {
    char copy[128];
    copy[0] = 0;
    SDL_LockMutex(guard);
    if (toast_msg[0] && (int32_t)(toast_until - ticks()) > 0) {
        strncpy(copy, toast_msg, sizeof(copy) - 1);
        copy[sizeof(copy) - 1] = 0;
    } else if (toast_msg[0]) {
        toast_msg[0] = 0;
    }
    SDL_UnlockMutex(guard);
    if (!copy[0]) return;
    int len = (int)strlen(copy);
    int est = len * 11 + 56;
    if (est < 260) est = 260;
    if (est > 900) est = 900;
    int x = (surface->w - est) / 2;
    int y = surface->h - 86;
    rrect(x, y, est, 48, 16, 0x0c141f, 232);
    rrect_border(x, y, est, 48, 16, 0x65efd1, 220);
    circle_fill(x + 22, y + 24, 5, 0x65efd1, 255);
    hud_text(x + 38, y + 14, 20, 1, est - 54, 0xf2f6ff, copy);
}

static int blit_frame_idx_to_surface(int idx) {
    if (idx < 0 || idx > 1 || !frame_buf[idx] || !surface) return 0;
    uint32_t *img = frame_buf[idx];
    int bytes = surface->w * 4;
    if (surface->pitch == bytes) {
        memcpy(surface->pixels, img, (size_t)bytes * (size_t)surface->h);
    } else {
        uint8_t *dst = (uint8_t *)surface->pixels;
        for (int row = 0; row < surface->h; row++) {
            memcpy(dst + row * surface->pitch, img + row * surface->w, (size_t)bytes);
        }
    }
    return 1;
}

int media_blit_last_frame(void) {
    if (!guard || !surface) return 0;
    int read_idx = -1;
    SDL_LockMutex(guard);
    if (has_decoded_frame && frame_buf[frame_decode_idx]) {
        read_idx = frame_decode_idx;
        frame_read_idx = read_idx;
    }
    SDL_UnlockMutex(guard);
    if (read_idx < 0) return 0;
    int ok = blit_frame_idx_to_surface(read_idx);
    SDL_LockMutex(guard);
    frame_read_idx = -1;
    SDL_UnlockMutex(guard);
    return ok;
}

void media_redraw_stream(int show_hud) {
    media_blit_last_frame();
    if (show_hud == 1) draw_hud_overlay();
    else if (show_hud == 2) draw_hud_single_line();
    draw_mouse_mode_overlay();
    draw_toast_overlay();
    present();
}

int media_show(int show_hud) {
    if (!guard) return 0;
    int read_idx = -1;
    SDL_LockMutex(guard);
    if (frame_ready && frame_buf[frame_decode_idx]) {
        read_idx = frame_decode_idx;
        frame_read_idx = read_idx;
        frame_ready = 0;
    }
    SDL_UnlockMutex(guard);
    if (read_idx < 0) return 0;

    blit_frame_idx_to_surface(read_idx);
    SDL_LockMutex(guard);
    frame_read_idx = -1;
    SDL_UnlockMutex(guard);
    if (show_hud == 1) draw_hud_overlay();
    else if (show_hud == 2) draw_hud_single_line();
    draw_mouse_mode_overlay();
    draw_toast_overlay();
    present();
    return 1;
}

void media_paste(const char *s, int len) {
    if (!guard || !s || len <= 0) return;
    if (len >= (int)sizeof(paste_buf)) len = (int)sizeof(paste_buf) - 1;
    SDL_LockMutex(guard);
    memcpy(paste_buf, s, (size_t)len);
    paste_buf[len] = 0;
    paste_len = len;
    SDL_UnlockMutex(guard);
}

int media_pop_paste(char *out, int cap) {
    if (!guard || !out || cap <= 0) return 0;
    int n = 0;
    SDL_LockMutex(guard);
    if (paste_len > 0) {
        n = paste_len < cap ? paste_len : cap;
        memcpy(out, paste_buf, (size_t)n);
        paste_len = 0;
        paste_buf[0] = 0;
    }
    SDL_UnlockMutex(guard);
    return n;
}

void media_input(int mode, int key, int shift) {
    SDL_AtomicSet(&cur_stream_mode, mode);
    hid_poll_stream();
    union { OrbisPadData d; uint8_t raw[512]; } pad_buf;
    memset(&pad_buf, 0, sizeof(pad_buf));
    int h = scePadGetHandle(uid, ORBIS_PAD_PORT_TYPE_STANDARD, 0);
    if (h < 0 || scePadReadState(h, &pad_buf.d) < 0 || !pad_buf.d.connected) mode = 0;
    const OrbisPadData data = pad_buf.d;
    unsigned b = data.buttons;
    unsigned char next[13] = {(unsigned char)mode, 0, 0, 0, 128, 128, 0, 128, 128, 0, 0, 0, 0};
    if (mode == 1) {
        unsigned map[] = {
            ORBIS_PAD_BUTTON_CROSS, ORBIS_PAD_BUTTON_CIRCLE, ORBIS_PAD_BUTTON_SQUARE,
            ORBIS_PAD_BUTTON_TRIANGLE, ORBIS_PAD_BUTTON_L1, ORBIS_PAD_BUTTON_R1,
            ORBIS_PAD_BUTTON_TOUCH_PAD, ORBIS_PAD_BUTTON_OPTIONS,
            ORBIS_PAD_BUTTON_L3, ORBIS_PAD_BUTTON_R3
        };
        for (int i = 0; i < 10; i++) {
            if (b & map[i]) next[1 + i / 8] |= 1 << (i % 8);
        }
        next[3] = (b >> 4) & 15;
        next[6] = data.analogButtons.l2;
        next[9] = data.analogButtons.r2;
        next[7] = data.rightStick.x;
        next[8] = data.rightStick.y;
    }
    if (mode == 1 || mode == 2) {
        int dz = SDL_AtomicGet(&cfg_deadzone);
        if (dz < 4 || dz > 44) dz = 14;
        next[4] = data.leftStick.x;
        next[5] = data.leftStick.y;
        next[7] = data.rightStick.x;
        next[8] = data.rightStick.y;
        for (int i = 4; i < 9; i++) {
            if (i != 6 && abs(next[i] - 128) < dz) next[i] = 128;
        }
    }
    if (mode == 2) {
        next[10] = (((b & (ORBIS_PAD_BUTTON_CROSS | ORBIS_PAD_BUTTON_R1)) || data.analogButtons.r2 >= 128) ? 1 : 0)
                 | (((b & (ORBIS_PAD_BUTTON_CIRCLE | ORBIS_PAD_BUTTON_L1)) || data.analogButtons.l2 >= 128) ? 2 : 0)
                 | ((b & ORBIS_PAD_BUTTON_UP) ? 4 : 0)
                 | ((b & ORBIS_PAD_BUTTON_DOWN) ? 8 : 0);
    }
    SDL_LockMutex(guard);
    memcpy(controls, next, 13);
    if (key && nkeys <= (int)sizeof(keys) - 2) {
        keys[nkeys++] = (unsigned char)key;
        keys[nkeys++] = (unsigned char)shift;
    }
    SDL_UnlockMutex(guard);
}

int pad_menu_combo(void) {
    static uint32_t opts_down_since = 0;
    static int opts_was_down = 0;
    static int opts_hold_fired = 0;
    static int opts_chord_used = 0;

    int opt = 0, touch = 0, l1 = 0, r1 = 0, l3 = 0, r3 = 0, tri = 0, sq = 0;
    int got_pad = 0;

    union { OrbisPadData d; uint8_t raw[512]; } pad_buf;
    memset(&pad_buf, 0, sizeof(pad_buf));
    int h = scePadGetHandle(uid, ORBIS_PAD_PORT_TYPE_STANDARD, 0);
    if (h >= 0 && scePadReadState(h, &pad_buf.d) >= 0 && pad_buf.d.connected) {
        unsigned b = pad_buf.d.buttons;
        opt   = (b & ORBIS_PAD_BUTTON_OPTIONS) != 0;
        touch = (b & ORBIS_PAD_BUTTON_TOUCH_PAD) != 0;
        l1    = (b & ORBIS_PAD_BUTTON_L1) != 0;
        r1    = (b & ORBIS_PAD_BUTTON_R1) != 0;
        l3    = (b & ORBIS_PAD_BUTTON_L3) != 0;
        r3    = (b & ORBIS_PAD_BUTTON_R3) != 0;
        tri   = (b & ORBIS_PAD_BUTTON_TRIANGLE) != 0;
        sq    = (b & ORBIS_PAD_BUTTON_SQUARE) != 0;
        got_pad = 1;
    } else if (pad && SDL_JoystickGetAttached(pad)) {
        int nb = SDL_JoystickNumButtons(pad);
        if (nb > 9)  opt   = SDL_JoystickGetButton(pad, 9) != 0;
        if (nb > 12) touch = SDL_JoystickGetButton(pad, 12) != 0;
        if (nb > 4)  l1    = SDL_JoystickGetButton(pad, 4) != 0;
        if (nb > 5)  r1    = SDL_JoystickGetButton(pad, 5) != 0;
        if (nb > 10) l3    = SDL_JoystickGetButton(pad, 10) != 0;
        if (nb > 11) r3    = SDL_JoystickGetButton(pad, 11) != 0;
        if (nb > 3)  tri   = SDL_JoystickGetButton(pad, 3) != 0;
        if (nb > 2)  sq    = SDL_JoystickGetButton(pad, 2) != 0;
        got_pad = 1;
    }

    if (!got_pad) {
        opts_was_down = 0;
        opts_hold_fired = 0;
        opts_chord_used = 0;
        return 0;
    }

    if (l3 && r3) {
        if (opt) opts_chord_used = 1;
        return 2;
    }

    if (opt) {
        uint32_t now = ticks();
        if (!opts_was_down) {
            opts_was_down = 1;
            opts_down_since = now;
            opts_hold_fired = 0;
            opts_chord_used = 0;
        }
        if (touch || (l1 && r1)) { opts_chord_used = 1; return 1; }
        if (r3)  { opts_chord_used = 1; return 2; }
        if (tri) { opts_chord_used = 1; return 3; }
        if (sq)  { opts_chord_used = 1; return 4; }
        if (l1 && !r1) { opts_chord_used = 1; return 5; }
        if (r1) { opts_chord_used = 1; return 0; }
        if (!opts_chord_used && !opts_hold_fired && (uint32_t)(now - opts_down_since) >= 550u) {
            opts_hold_fired = 1;
            return 1;
        }
        if (opts_hold_fired) return 1;
        return 0;
    }

    opts_was_down = 0;
    opts_hold_fired = 0;
    opts_chord_used = 0;
    return 0;
}

void media_controls(unsigned char *out, int pop_key) {
    if (!guard || !out) return;
    SDL_LockMutex(guard);
    memcpy(out, controls, 11);
    out[11] = 0;
    out[12] = 0;
    if (pop_key && nkeys >= 2) {
        memcpy(out + 11, keys, 2);
        nkeys -= 2;
        memmove(keys, keys + 2, (size_t)nkeys);
    }
    SDL_UnlockMutex(guard);
}
