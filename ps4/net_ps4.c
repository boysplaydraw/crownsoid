/* Included by platform.c. Native PS4 libSceNet TCP/UDP + gateway HTTPS helpers. */
#define SCE_NET_SOL_SOCKET      0xffff
#define SCE_NET_SO_SNDBUF       0x1001
#define SCE_NET_SO_RCVBUF       0x1002
#define SCE_NET_SO_NBIO         0x1200
#define SCE_NET_IPPROTO_TCP     6
#define SCE_NET_TCP_NODELAY     1
#define SCE_NET_MSG_DONTWAIT    0x80
#define SCE_NET_ERROR_EINTR       ((int)0x80410104)
#define SCE_NET_ERROR_EWOULDBLOCK ((int)0x80410123)
#define SCE_NET_ERROR_EINPROGRESS ((int)0x80410124)

extern int play_stopping(void);
static SDL_mutex *net_guard;
static int active_tcp_fd = -1;
static int active_udp_fd = -1;

static void net_guard_init(void) {
    if (!net_guard) net_guard = SDL_CreateMutex();
}

void net_abort_active(void) {
    if (!net_guard) return;
    SDL_LockMutex(net_guard);
    int tcp = active_tcp_fd;
    int udp = active_udp_fd;
    SDL_UnlockMutex(net_guard);
    if (tcp >= 0) sceNetSocketAbort(tcp, 0);
    if (udp >= 0) sceNetSocketAbort(udp, 0);
}

static void track_tcp(int fd) {
    net_guard_init();
    SDL_LockMutex(net_guard);
    active_tcp_fd = fd;
    SDL_UnlockMutex(net_guard);
}

static void track_udp(int fd) {
    net_guard_init();
    SDL_LockMutex(net_guard);
    active_udp_fd = fd;
    SDL_UnlockMutex(net_guard);
}

static void set_nbio(int fd, int on) {
    int val = on ? 1 : 0;
    sceNetSetsockopt(fd, SCE_NET_SOL_SOCKET, SCE_NET_SO_NBIO, &val, sizeof(val));
}

int net_resolve(const char *host, uint32_t *out_ip_be) {
    if (!host || !*host || !out_ip_be || net_pool < 0) return -1;
    uint32_t ip = 0;
    if (sceNetInetPton(ORBIS_NET_AF_INET, host, &ip) == 1) {
        *out_ip_be = ip;
        return 0;
    }
    OrbisNetId rid = sceNetResolverCreate("crown-dns", net_pool, 0);
    if (rid < 0) return -1;
    OrbisNetInAddr addr = {0};
    int rc = sceNetResolverStartNtoa(rid, host, &addr, 5000000, 2, 0);
    sceNetResolverDestroy(rid);
    if (rc < 0 || addr.s_addr == 0) return -1;
    *out_ip_be = addr.s_addr;
    return 0;
}

int net_tcp_connect(uint32_t ip_be, uint16_t port) {
    if (ip_be == 0 || port == 0) return -1;
    int fd = sceNetSocket("crown-wss", ORBIS_NET_AF_INET, ORBIS_NET_SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int one = 1;
    sceNetSetsockopt(fd, SCE_NET_IPPROTO_TCP, SCE_NET_TCP_NODELAY, &one, sizeof(one));
    OrbisNetSockaddr addr = {0};
    addr.len = sizeof(addr);
    addr.sa_family = ORBIS_NET_AF_INET;
    uint16_t p = sceNetHtons(port);
    memcpy(addr.sa_data, &p, 2);
    memcpy(addr.sa_data + 2, &ip_be, 4);

    track_tcp(fd);
    int rc = sceNetConnect(fd, &addr, sizeof(addr));
    if (rc < 0) {
        track_tcp(-1);
        sceNetSocketClose(fd);
        return -1;
    }
    set_nbio(fd, 1);
    return fd;
}

/* Sends all bytes using short waits on EWOULDBLOCK. Returns len on success, -1 on error. */
int net_tcp_send_all(int fd, const unsigned char *buf, int len) {
    int total = 0;
    uint32_t start = ticks();
    while (total < len) {
        if (play_stopping() == 1) return -1;
        int rc = sceNetSend(fd, buf + total, (size_t)(len - total), SCE_NET_MSG_DONTWAIT);
        if (rc > 0) {
            total += rc;
            continue;
        }
        if (rc == SCE_NET_ERROR_EWOULDBLOCK || rc == SCE_NET_ERROR_EINTR ||
            rc == SCE_NET_ERROR_EINPROGRESS) {
            if ((uint32_t)(ticks() - start) > 6000u) return -1;
            pause_ms(2);
            continue;
        }
        return -1;
    }
    return total;
}

/* Returns >0 bytes, 0 EOF, -1 would-block, -2 fatal error. */
int net_tcp_recv_nb(int fd, unsigned char *buf, int cap) {
    int rc = sceNetRecv(fd, buf, (size_t)cap, SCE_NET_MSG_DONTWAIT);
    if (rc > 0) return rc;
    if (rc == 0) return 0;
    if (rc == SCE_NET_ERROR_EWOULDBLOCK || rc == SCE_NET_ERROR_EINTR ||
        rc == SCE_NET_ERROR_EINPROGRESS) {
        return -1;
    }
    return -2;
}

static uint32_t detect_local_ip_be(void) {
    /* Try probing via UDP connect (does not transmit any packet). */
    int probe = sceNetSocket("crown-ip", ORBIS_NET_AF_INET, ORBIS_NET_SOCK_DGRAM, 0);
    if (probe >= 0) {
        OrbisNetSockaddr dst = {0}, src = {0};
        dst.len = sizeof(dst);
        dst.sa_family = ORBIS_NET_AF_INET;
        uint16_t port = sceNetHtons(53);
        uint32_t ip = 0;
        sceNetInetPton(ORBIS_NET_AF_INET, "8.8.8.8", &ip);
        memcpy(dst.sa_data, &port, 2);
        memcpy(dst.sa_data + 2, &ip, 4);
        if (sceNetConnect(probe, &dst, sizeof(dst)) >= 0) {
            OrbisNetSocklen_t slen = sizeof(src);
            if (sceNetGetsockname(probe, &src, &slen) >= 0) {
                uint32_t local = 0;
                memcpy(&local, src.sa_data + 2, 4);
                sceNetSocketClose(probe);
                if (local != 0) return local;
            }
        }
        sceNetSocketClose(probe);
    }
    struct OrbisNetIfEntry entry;
    memset(&entry, 0, sizeof(entry));
    if (sceNetGetIfList(SCE_NET_IF_NAME_ETH0, &entry, 1) >= 0 && entry.IPAddress != 0) {
        return (uint32_t)entry.IPAddress;
    }
    memset(&entry, 0, sizeof(entry));
    if (sceNetGetIfList(SCE_NET_IF_NAME_WLAN0, &entry, 1) >= 0 && entry.IPAddress != 0) {
        return (uint32_t)entry.IPAddress;
    }
    return 0;
}

int net_udp_open(uint32_t *out_local_ip_be, uint16_t *out_local_port) {
    int fd = sceNetSocket("crown-rtp", ORBIS_NET_AF_INET, ORBIS_NET_SOCK_DGRAM, 0);
    if (fd < 0) return -1;
    int rcv = 2 * 1024 * 1024;
    int snd = 512 * 1024;
    sceNetSetsockopt(fd, SCE_NET_SOL_SOCKET, SCE_NET_SO_RCVBUF, &rcv, sizeof(rcv));
    sceNetSetsockopt(fd, SCE_NET_SOL_SOCKET, SCE_NET_SO_SNDBUF, &snd, sizeof(snd));
    set_nbio(fd, 1);

    OrbisNetSockaddr bind_addr = {0};
    bind_addr.len = sizeof(bind_addr);
    bind_addr.sa_family = ORBIS_NET_AF_INET;
    if (sceNetBind(fd, &bind_addr, sizeof(bind_addr)) < 0) {
        sceNetSocketClose(fd);
        return -1;
    }
    OrbisNetSockaddr actual = {0};
    OrbisNetSocklen_t alen = sizeof(actual);
    if (sceNetGetsockname(fd, &actual, &alen) < 0) {
        sceNetSocketClose(fd);
        return -1;
    }
    uint16_t port_be = 0;
    memcpy(&port_be, actual.sa_data, 2);
    if (out_local_port) *out_local_port = sceNetNtohs(port_be);
    if (out_local_ip_be) *out_local_ip_be = detect_local_ip_be();
    track_udp(fd);
    return fd;
}

int net_udp_sendto(int fd, uint32_t ip_be, uint16_t port, const unsigned char *buf, int len) {
    if (fd < 0 || ip_be == 0 || port == 0 || !buf || len <= 0) return -1;
    OrbisNetSockaddr addr = {0};
    addr.len = sizeof(addr);
    addr.sa_family = ORBIS_NET_AF_INET;
    uint16_t p = sceNetHtons(port);
    memcpy(addr.sa_data, &p, 2);
    memcpy(addr.sa_data + 2, &ip_be, 4);
    int rc = sceNetSendto(fd, buf, (size_t)len, SCE_NET_MSG_DONTWAIT, &addr, sizeof(addr));
    return rc >= 0 ? rc : -1;
}

/* Returns >0 bytes received, 0 would-block, <0 fatal error. */
int net_udp_recvfrom_nb(int fd, unsigned char *buf, int cap,
                        uint32_t *out_ip_be, uint16_t *out_port) {
    OrbisNetSockaddr src = {0};
    OrbisNetSocklen_t slen = sizeof(src);
    int rc = sceNetRecvfrom(fd, buf, (size_t)cap, SCE_NET_MSG_DONTWAIT, &src, &slen);
    if (rc > 0) {
        if (out_port) {
            uint16_t p = 0;
            memcpy(&p, src.sa_data, 2);
            *out_port = sceNetNtohs(p);
        }
        if (out_ip_be) {
            uint32_t ip = 0;
            memcpy(&ip, src.sa_data + 2, 4);
            *out_ip_be = ip;
        }
        return rc;
    }
    if (rc == 0 || rc == SCE_NET_ERROR_EWOULDBLOCK || rc == SCE_NET_ERROR_EINTR) return 0;
    return -1;
}

void net_close(int fd) {
    if (fd < 0) return;
    net_guard_init();
    SDL_LockMutex(net_guard);
    if (active_tcp_fd == fd) active_tcp_fd = -1;
    if (active_udp_fd == fd) active_udp_fd = -1;
    SDL_UnlockMutex(net_guard);
    sceNetSocketClose(fd);
}

void net_abort(int fd) {
    if (fd >= 0) sceNetSocketAbort(fd, 0);
}

static int valid_gw_host(const char *host) {
    if (!host || !*host) return 0;
    size_t len = strlen(host);
    if (len < 16 || len > 253) return 0;
    if (strcasecmp(host, "cloud.boosteroid.com") == 0) return 0;
    const char *suffix = ".boosteroid.com";
    size_t slen = strlen(suffix);
    if (len <= slen || strcasecmp(host + len - slen, suffix) != 0) return 0;
    int dot_prev = 1;
    unsigned char prev = 0;
    for (size_t i = 0; i < len; i++) {
        unsigned char c = (unsigned char)host[i];
        if (c == '.') {
            if (dot_prev || prev == '-') return 0;
            dot_prev = 1;
        } else if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
                   (c >= '0' && c <= '9') || c == '-') {
            if (dot_prev && c == '-') return 0;
            dot_prev = 0;
        } else {
            return 0;
        }
        prev = c;
    }
    return !dot_prev && prev != '-';
}

/* Thread-safe synchronous HTTPS request strictly limited to *.boosteroid.com/webrtc/api/.
 * Sends NO account Authorization, Authorization-Data, or Cookie headers. */
int gw_http_request_timeout(const char *host, const char *path, const char *body,
                            unsigned char *out_buf, int out_cap, int *out_len,
                            int timeout_ms) {
    if (http < 0 || !host || !path || !out_buf || out_cap <= 0 || !out_len) return -1;
    *out_len = 0;
    if (timeout_ms < 1500) timeout_ms = 1500;
    if (timeout_ms > 15000) timeout_ms = 15000;
    size_t plen = strlen(path);
    if (plen < 12 || plen > 1024 || strncmp(path, "/webrtc/api/", 12) != 0 || strstr(path, "..") != NULL) return -1;
    for (size_t i = 0; i < plen; i++) {
        unsigned char ch = (unsigned char)path[i];
        if (ch <= 0x20 || ch == 0x7f) return -1;
    }
    char clean_host[260] = {0};
    const char *colon = strchr(host, ':');
    size_t hlen = colon ? (size_t)(colon - host) : strlen(host);
    if (hlen >= sizeof(clean_host)) return -1;
    memcpy(clean_host, host, hlen);
    clean_host[hlen] = 0;
    if (!valid_gw_host(clean_host)) return -1;

    char url[1400];
    int ulen = snprintf(url, sizeof(url), "https://%s%s", clean_host, path);
    if (ulen <= 0 || ulen >= (int)sizeof(url)) return -1;

    int t = -1, c = -1, r = -1, code = -10, got = 0;
    uint32_t to_us = (uint32_t)timeout_ms * 1000u;
    size_t blen = body ? strlen(body) : 0;
    t = sceHttpCreateTemplate(http, "Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)", ORBIS_HTTP_VERSION_1_1, 0);
    if (t < 0) goto done;
    code = -11;
    if (sceHttpSetAutoRedirect(t, 0) < 0) goto done;
    sceHttpSetResolveTimeOut(t, to_us);
    sceHttpSetConnectTimeOut(t, to_us);
    sceHttpSetRecvTimeOut(t, to_us);
    sceHttpSetSendTimeOut(t, to_us);
    code = -12;
    c = sceHttpCreateConnectionWithURL(t, url, 0);
    if (c < 0) goto done;
    code = -13;
    r = sceHttpCreateRequestWithURL(c, blen ? ORBIS_METHOD_POST : ORBIS_METHOD_GET, url, blen);
    if (r < 0) goto done;
    code = -14;
    if (sceHttpAddRequestHeader(r, "Origin", "https://cloud.boosteroid.com", 0) < 0) goto done;
    if (sceHttpAddRequestHeader(r, "Accept", "application/json", 0) < 0) goto done;
    if (sceHttpAddRequestHeader(r, "Accept-Encoding", "identity", 0) < 0) goto done;
    if (sceHttpAddRequestHeader(r, "Cache-Control", "no-cache", 0) < 0) goto done;
    if (blen && sceHttpAddRequestHeader(r, "Content-Type", "application/json", 0) < 0) goto done;
    if (sceHttpSendRequest(r, blen ? body : NULL, blen) < 0) { code = -15; goto done; }
    if (sceHttpGetStatusCode(r, &code) < 0) { code = -16; goto done; }
    if (code < 200 || code >= 300) goto done;
    while (got < out_cap) {
        int n = sceHttpReadData(r, out_buf + got, (size_t)(out_cap - got));
        if (n < 0) {
            code = -17;
            goto done;
        }
        if (n == 0) break;
        got += n;
    }
    *out_len = got;
done:
    if (r >= 0) sceHttpDeleteRequest(r);
    if (c >= 0) sceHttpDeleteConnection(c);
    if (t >= 0) sceHttpDeleteTemplate(t);
    return code;
}

int gw_http_request(const char *host, const char *path, const char *body,
                    unsigned char *out_buf, int out_cap, int *out_len) {
    return gw_http_request_timeout(host, path, body, out_buf, out_cap, out_len, 10000);
}
