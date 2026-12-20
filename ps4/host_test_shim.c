/* Host-only test shim for Windows x64 unit/E2E tests of tls.c, codecs.cpp, and rtc.rs. */
#include <stdint.h>
#include <stddef.h>
#include <windows.h>
#include <bcrypt.h>

int entropy_bytes(void *out, size_t len) {
    if (!out || len == 0) return 0;
    return BCryptGenRandom(NULL, (PUCHAR)out, (ULONG)len, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0 ? 0 : -1;
}

uint32_t ticks(void) {
    return (uint32_t)GetTickCount64();
}

void pause_ms(int ms) {
    if (ms > 0) Sleep((DWORD)ms);
}

int net_tcp_send_all(int fd, const unsigned char *buf, int len) {
    (void)fd; (void)buf; (void)len;
    return -1;
}

int net_tcp_recv_nb(int fd, unsigned char *buf, int cap) {
    (void)fd; (void)buf; (void)cap;
    return -2;
}

void net_close(int fd) {
    (void)fd;
}
