/* Included by platform.c. Physical USB Keyboard (libSceKeyboard) & USB Mouse (libSceMouse). */
#include <orbis/Keyboard.h>

typedef struct {
    uint64_t timestamp;
    uint8_t  connected;
    uint8_t  pad[3];
    uint32_t buttons;
    int32_t  x_axis;
    int32_t  y_axis;
    int32_t  wheel;
    int32_t  tilt;
    uint8_t  reserve[8];
} Ps4MouseData;

extern int32_t sceMouseInit(void);
extern int32_t sceMouseOpen(int32_t userId, int32_t type, int32_t index, void *param);
extern int32_t sceMouseRead(int32_t handle, Ps4MouseData *data, int32_t num);
extern int32_t sceMouseClose(int32_t handle);

static int hid_kbd_handle = -1;
static int hid_mouse_handle = -1;
static int hid_kbd_ready = 0;
static int hid_mouse_ready = 0;
static uint32_t hid_next_retry = 0;

/* Pressed VK bitset (256 bits) for diffing USB keyboard press/release events. */
static uint8_t hid_vk_prev[32];
static uint32_t hid_mouse_btns_prev = 0;

/* Ring queue of USB HID events drained by the streaming thread. */
#define HID_QUEUE_CAP 128
typedef struct {
    int kind; /* 1=key(vk,down), 2=move(dx,dy), 3=mbtn(btn,down), 4=wheel(delta) */
    int a, b, c;
} HidEvent;
static HidEvent hid_q[HID_QUEUE_CAP];
static int hid_q_head = 0, hid_q_tail = 0;
static SDL_mutex *hid_guard;

static void hid_push(int kind, int a, int b, int c) {
    if (!hid_guard) return;
    SDL_LockMutex(hid_guard);
    int next = (hid_q_tail + 1) % HID_QUEUE_CAP;
    if (next != hid_q_head) {
        hid_q[hid_q_tail].kind = kind;
        hid_q[hid_q_tail].a = a;
        hid_q[hid_q_tail].b = b;
        hid_q[hid_q_tail].c = c;
        hid_q_tail = next;
    }
    SDL_UnlockMutex(hid_guard);
}

int media_hid_pop(int *kind, int *a, int *b, int *c) {
    if (!hid_guard || !kind || !a || !b || !c) return 0;
    int got = 0;
    SDL_LockMutex(hid_guard);
    if (hid_q_head != hid_q_tail) {
        HidEvent ev = hid_q[hid_q_head];
        hid_q_head = (hid_q_head + 1) % HID_QUEUE_CAP;
        *kind = ev.kind;
        *a = ev.a;
        *b = ev.b;
        *c = ev.c;
        got = 1;
    }
    SDL_UnlockMutex(hid_guard);
    return got;
}

static void hid_try_open(void) {
    if (uid < 0) return;
    uint32_t now = ticks();
    if ((int32_t)(now - hid_next_retry) < 0) return;
    hid_next_retry = now + 2000;

    if (hid_kbd_ready && hid_kbd_handle < 0) {
        int h = sceKeyboardOpen(uid, 0, 0, NULL);
        if (h >= 0) hid_kbd_handle = h;
    }
    if (hid_mouse_ready && hid_mouse_handle < 0) {
        int h = sceMouseOpen(uid, 0, 0, NULL);
        if (h >= 0) hid_mouse_handle = h;
    }
}

static void hid_init(void) {
    if (!hid_guard) hid_guard = SDL_CreateMutex();
    if (sceSysmoduleLoadModuleInternal(ORBIS_SYSMODULE_INTERNAL_KEYBOARD) == 0 ||
        sceSysmoduleLoadModule(ORBIS_SYSMODULE_KEYBOARD) == 0) {
        if (sceKeyboardInit() >= 0) hid_kbd_ready = 1;
    }
    if (sceSysmoduleLoadModule(ORBIS_SYSMODULE_MOUSE) == 0) {
        if (sceMouseInit() >= 0) hid_mouse_ready = 1;
    }
    hid_next_retry = 0;
    hid_try_open();
}

static void hid_shutdown(void) {
    if (hid_kbd_handle >= 0) { sceKeyboardClose(hid_kbd_handle); hid_kbd_handle = -1; }
    if (hid_mouse_handle >= 0) { sceMouseClose(hid_mouse_handle); hid_mouse_handle = -1; }
    if (hid_guard) { SDL_DestroyMutex(hid_guard); hid_guard = NULL; }
}

static uint8_t usb_hid_to_vk(uint16_t code) {
    if (code >= 0x04 && code <= 0x1D) return (uint8_t)('A' + (code - 0x04));
    if (code >= 0x1E && code <= 0x26) return (uint8_t)('1' + (code - 0x1E));
    if (code == 0x27) return '0';
    if (code >= 0x3A && code <= 0x45) return (uint8_t)(112 + (code - 0x3A)); /* F1..F12 */
    switch (code) {
        case 0x28: return 13;  /* Enter */
        case 0x29: return 27;  /* Esc */
        case 0x2A: return 8;   /* Backspace */
        case 0x2B: return 9;   /* Tab */
        case 0x2C: return 32;  /* Space */
        case 0x2D: return 189; /* - */
        case 0x2E: return 187; /* = */
        case 0x2F: return 219; /* [ */
        case 0x30: return 221; /* ] */
        case 0x31: return 220; /* \ */
        case 0x33: return 186; /* ; */
        case 0x34: return 222; /* ' */
        case 0x35: return 192; /* ` */
        case 0x36: return 188; /* , */
        case 0x37: return 190; /* . */
        case 0x38: return 191; /* / */
        case 0x39: return 20;  /* CapsLock */
        case 0x49: return 45;  /* Insert */
        case 0x4A: return 36;  /* Home */
        case 0x4B: return 33;  /* PageUp */
        case 0x4C: return 46;  /* Delete */
        case 0x4D: return 35;  /* End */
        case 0x4E: return 34;  /* PageDown */
        case 0x4F: return 39;  /* Right */
        case 0x50: return 37;  /* Left */
        case 0x51: return 40;  /* Down */
        case 0x52: return 38;  /* Up */
        default: return 0;
    }
}

static void hid_reset_stream_state(void) {
    memset(hid_vk_prev, 0, sizeof(hid_vk_prev));
    hid_mouse_btns_prev = 0;
    if (hid_guard) {
        SDL_LockMutex(hid_guard);
        hid_q_head = hid_q_tail = 0;
        SDL_UnlockMutex(hid_guard);
    }
}

static void hid_set_bit(uint8_t *bits, uint8_t vk) {
    bits[vk >> 3] |= (uint8_t)(1u << (vk & 7));
}

static void hid_poll_stream(void) {
    hid_try_open();

    if (hid_kbd_handle >= 0) {
        union { OrbisKeyboardData d; uint8_t raw[512]; } kd_buf;
        memset(&kd_buf, 0, sizeof(kd_buf));
        if (sceKeyboardReadState(hid_kbd_handle, &kd_buf.d) >= 0) {
            const OrbisKeyboardData kd = kd_buf.d;
            uint8_t cur[32];
            memset(cur, 0, sizeof(cur));
            if (kd.mods & ORBIS_KEYBOARD_MOD_LEFT_CTRL)   hid_set_bit(cur, 162);
            if (kd.mods & ORBIS_KEYBOARD_MOD_RIGHT_CTRL)  hid_set_bit(cur, 163);
            if (kd.mods & ORBIS_KEYBOARD_MOD_LEFT_SHIFT)  hid_set_bit(cur, 160);
            if (kd.mods & ORBIS_KEYBOARD_MOD_RIGHT_SHIFT) hid_set_bit(cur, 161);
            if (kd.mods & ORBIS_KEYBOARD_MOD_LEFT_ALT)    hid_set_bit(cur, 164);
            if (kd.mods & ORBIS_KEYBOARD_MOD_RIGHT_ALT)   hid_set_bit(cur, 165);
            if (kd.mods & ORBIS_KEYBOARD_MOD_LEFT_META)   hid_set_bit(cur, 91);

            int n = kd.nkeys;
            if (n > 32) n = 32;
            for (int i = 0; i < n; i++) {
                uint8_t vk = usb_hid_to_vk(kd.keycodes[i]);
                if (vk) hid_set_bit(cur, vk);
            }

            for (int vk = 1; vk < 256; vk++) {
                int was = (hid_vk_prev[vk >> 3] >> (vk & 7)) & 1;
                int now_on = (cur[vk >> 3] >> (vk & 7)) & 1;
                if (was != now_on) hid_push(1, vk, now_on, 0);
            }
            memcpy(hid_vk_prev, cur, sizeof(cur));
        }
    }

    if (hid_mouse_handle >= 0) {
        union { Ps4MouseData d[8]; uint8_t raw[512]; } md_buf;
        memset(&md_buf, 0, sizeof(md_buf));
        int count = sceMouseRead(hid_mouse_handle, md_buf.d, 8);
        if (count > 0) {
            if (count > 8) count = 8;
            int dx = 0, dy = 0, wheel = 0;
            uint32_t btns = hid_mouse_btns_prev;
            for (int i = 0; i < count; i++) {
                Ps4MouseData m = md_buf.d[i];
                if (!m.connected) continue;
                dx += m.x_axis;
                dy += m.y_axis;
                wheel += m.wheel;
                uint32_t b = m.buttons;
                if (b != btns) {
                    /* PS4 bit0=left(btn 0), bit1=right(btn 2), bit2=middle(btn 1). */
                    const int map[3] = {0, 2, 1};
                    for (int k = 0; k < 3; k++) {
                        int was = (btns >> k) & 1;
                        int on = (b >> k) & 1;
                        if (was != on) hid_push(3, map[k], on, 0);
                    }
                    btns = b;
                }
            }
            hid_mouse_btns_prev = btns;
            if (dx != 0 || dy != 0) hid_push(2, dx, dy, 0);
            if (wheel != 0) hid_push(4, wheel, 0, 0);
        }
    }
}

/* Poll USB keyboard for menu navigation when NOT streaming. Returns PS4 button code or -1. */
static int hid_menu_event(void) {
    hid_try_open();
    if (hid_kbd_handle < 0) return -1;
    union { OrbisKeyboardData d; uint8_t raw[512]; } kd_buf;
    memset(&kd_buf, 0, sizeof(kd_buf));
    if (sceKeyboardReadState(hid_kbd_handle, &kd_buf.d) < 0) return -1;
    const OrbisKeyboardData kd = kd_buf.d;
    uint8_t cur[32];
    memset(cur, 0, sizeof(cur));
    int n = kd.nkeys;
    if (n > 32) n = 32;
    int hit = -1;
    for (int i = 0; i < n; i++) {
        uint8_t vk = usb_hid_to_vk(kd.keycodes[i]);
        if (!vk) continue;
        hid_set_bit(cur, vk);
        int was = (hid_vk_prev[vk >> 3] >> (vk & 7)) & 1;
        if (!was && hit < 0) {
            switch (vk) {
                case 13: hit = 0; break;   /* Enter -> Cross */
                case 27: hit = 1; break;   /* Esc -> Circle */
                case 38: hit = 13; break;  /* Up */
                case 40: hit = 14; break;  /* Down */
                case 37: hit = 15; break;  /* Left */
                case 39: hit = 16; break;  /* Right */
                case 8:  hit = 2; break;   /* Backspace -> Square */
                case 9:  hit = 4; break;   /* Tab -> L1 */
                case 121: hit = 200; break; /* F10 -> Stream menu */
                default: break;
            }
        }
    }
    memcpy(hid_vk_prev, cur, sizeof(cur));
    return hit;
}
