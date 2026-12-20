/* Standalone TLS 1.2/1.3 (WSS), DTLS 1.2 + DTLS-SRTP (WebRTC), and crypto helpers.
 * Compiles identically for PS4 (x86_64-freebsd / OpenOrbis) and Windows host tests. */
#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <ctype.h>

#include <psa/crypto.h>
#include <mbedtls/entropy.h>
#include <mbedtls/ctr_drbg.h>
#include <mbedtls/ssl.h>
#include <mbedtls/x509_crt.h>
#include <mbedtls/pk.h>
#include <mbedtls/sha1.h>
#include <mbedtls/sha256.h>
#include <mbedtls/md.h>
#include <mbedtls/aes.h>
#include <mbedtls/gcm.h>
#include <mbedtls/error.h>
#include <mbedtls/version.h>

/* Platform hooks provided by platform.c (PS4) or test harness (Windows host). */
extern int entropy_bytes(void *out, size_t len);
extern uint32_t ticks(void);
extern void pause_ms(int ms);
extern int net_tcp_send_all(int fd, const unsigned char *buf, int len);
extern int net_tcp_recv_nb(int fd, unsigned char *buf, int cap);
extern void net_close(int fd);

static int g_crypto_ready = 0;
static mbedtls_entropy_context g_entropy;
static mbedtls_ctr_drbg_context g_drbg;

int mbedtls_hardware_poll(void *data, unsigned char *output, size_t len, size_t *olen) {
    (void)data;
    if (!output || !olen) return MBEDTLS_ERR_ENTROPY_SOURCE_FAILED;
    if (len == 0) {
        *olen = 0;
        return 0;
    }
    if (entropy_bytes(output, len) < 0) return MBEDTLS_ERR_ENTROPY_SOURCE_FAILED;
    *olen = len;
    return 0;
}

int ps4_crypto_init(void) {
    if (g_crypto_ready) return 0;
    psa_status_t st = psa_crypto_init();
    if (st != PSA_SUCCESS) return -1;
    mbedtls_entropy_init(&g_entropy);
    mbedtls_ctr_drbg_init(&g_drbg);
    const unsigned char pers[] = "crownsoid-ps4-tls";
    if (mbedtls_ctr_drbg_seed(&g_drbg, mbedtls_entropy_func, &g_entropy,
                              pers, sizeof(pers) - 1) != 0) {
        return -2;
    }
    g_crypto_ready = 1;
    return 0;
}

/* =========================== WSS TLS CLIENT =========================== */

typedef struct {
    int fd;
    mbedtls_ssl_context ssl;
    mbedtls_ssl_config conf;
    mbedtls_x509_crt cacert;
    int closed;
} TlsCtx;

static int tls_bio_send(void *ctx, const unsigned char *buf, size_t len) {
    TlsCtx *t = (TlsCtx *)ctx;
    if (t->fd < 0 || t->closed) return MBEDTLS_ERR_SSL_CONN_EOF;
    if (len > 0x7fffffff) len = 0x7fffffff;
    int rc = net_tcp_send_all(t->fd, buf, (int)len);
    return rc > 0 ? rc : MBEDTLS_ERR_SSL_CONN_EOF;
}

static int tls_bio_recv(void *ctx, unsigned char *buf, size_t len) {
    TlsCtx *t = (TlsCtx *)ctx;
    if (t->fd < 0 || t->closed) return MBEDTLS_ERR_SSL_CONN_EOF;
    if (len > 0x7fffffff) len = 0x7fffffff;
    int rc = net_tcp_recv_nb(t->fd, buf, (int)len);
    if (rc > 0) return rc;
    if (rc == 0) return MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY;
    if (rc == -1) return MBEDTLS_ERR_SSL_WANT_READ;
    return MBEDTLS_ERR_SSL_CONN_EOF;
}

static volatile int g_tls_last_err = 0;
int tls_last_error(void) { return g_tls_last_err; }

int tls_test_ca_parse(const unsigned char *ca_pem, size_t ca_len) {
    if (!ca_pem || ca_len == 0) return -1;
    mbedtls_x509_crt cacert;
    mbedtls_x509_crt_init(&cacert);
    unsigned char *ca_copy = (unsigned char *)malloc(ca_len + 1);
    if (!ca_copy) {
        mbedtls_x509_crt_free(&cacert);
        return -2;
    }
    memcpy(ca_copy, ca_pem, ca_len);
    ca_copy[ca_len] = 0;
    int rc = mbedtls_x509_crt_parse(&cacert, ca_copy, ca_len + 1);
    free(ca_copy);
    mbedtls_x509_crt_free(&cacert);
    return rc;
}

void *tls_open(int fd, const char *host, const unsigned char *ca_pem, size_t ca_len) {
    g_tls_last_err = 0;
    if (fd < 0 || !host || !ca_pem || ca_len == 0) { g_tls_last_err = -100; return NULL; }
    if (ps4_crypto_init() != 0) { g_tls_last_err = -101; return NULL; }

    TlsCtx *t = (TlsCtx *)calloc(1, sizeof(TlsCtx));
    if (!t) { g_tls_last_err = -104; return NULL; }
    t->fd = fd;
    mbedtls_ssl_init(&t->ssl);
    mbedtls_ssl_config_init(&t->conf);
    mbedtls_x509_crt_init(&t->cacert);

    /* Parse CA bundle (must include trailing NUL for PEM parser). */
    unsigned char *ca_copy = (unsigned char *)malloc(ca_len + 1);
    if (!ca_copy) { g_tls_last_err = -104; goto fail; }
    memcpy(ca_copy, ca_pem, ca_len);
    ca_copy[ca_len] = 0;
    int rc = mbedtls_x509_crt_parse(&t->cacert, ca_copy, ca_len + 1);
    free(ca_copy);
    if (rc < 0) { g_tls_last_err = -102; goto fail; }

    rc = mbedtls_ssl_config_defaults(&t->conf, MBEDTLS_SSL_IS_CLIENT,
                                     MBEDTLS_SSL_TRANSPORT_STREAM,
                                     MBEDTLS_SSL_PRESET_DEFAULT);
    if (rc != 0) { g_tls_last_err = rc; goto fail; }
    mbedtls_ssl_conf_authmode(&t->conf, MBEDTLS_SSL_VERIFY_REQUIRED);
    mbedtls_ssl_conf_ca_chain(&t->conf, &t->cacert, NULL);
    mbedtls_ssl_conf_rng(&t->conf, mbedtls_ctr_drbg_random, &g_drbg);

    rc = mbedtls_ssl_setup(&t->ssl, &t->conf);
    if (rc != 0) { g_tls_last_err = rc; goto fail; }
    rc = mbedtls_ssl_set_hostname(&t->ssl, host);
    if (rc != 0) { g_tls_last_err = rc; goto fail; }
    mbedtls_ssl_set_bio(&t->ssl, t, tls_bio_send, tls_bio_recv, NULL);

    uint32_t start = ticks();
    for (;;) {
        rc = mbedtls_ssl_handshake(&t->ssl);
        if (rc == 0) return t;
        if (rc == MBEDTLS_ERR_SSL_WANT_READ || rc == MBEDTLS_ERR_SSL_WANT_WRITE ||
            rc == MBEDTLS_ERR_SSL_CRYPTO_IN_PROGRESS) {
            if ((uint32_t)(ticks() - start) > 15000u) { g_tls_last_err = -103; goto fail; }
            pause_ms(5);
            continue;
        }
        g_tls_last_err = rc;
        goto fail;
    }

fail:
    mbedtls_x509_crt_free(&t->cacert);
    mbedtls_ssl_free(&t->ssl);
    mbedtls_ssl_config_free(&t->conf);
    free(t);
    return NULL;
}

int tls_send(void *ctx, const unsigned char *buf, int len) {
    if (!ctx || !buf || len <= 0) return -1;
    TlsCtx *t = (TlsCtx *)ctx;
    int sent = 0;
    uint32_t start = ticks();
    while (sent < len) {
        int rc = mbedtls_ssl_write(&t->ssl, buf + sent, (size_t)(len - sent));
        if (rc > 0) {
            sent += rc;
            continue;
        }
        if (rc == MBEDTLS_ERR_SSL_WANT_READ || rc == MBEDTLS_ERR_SSL_WANT_WRITE) {
            if ((uint32_t)(ticks() - start) > 6000u) return -1;
            pause_ms(2);
            continue;
        }
        return -1;
    }
    return sent;
}

/* Returns >0 bytes read, 0 EOF, -1 would-block, -2 error. */
int tls_recv_nb(void *ctx, unsigned char *buf, int cap) {
    if (!ctx || !buf || cap <= 0) return -2;
    TlsCtx *t = (TlsCtx *)ctx;
    int rc = mbedtls_ssl_read(&t->ssl, buf, (size_t)cap);
    if (rc > 0) return rc;
    if (rc == MBEDTLS_ERR_SSL_WANT_READ || rc == MBEDTLS_ERR_SSL_WANT_WRITE) return -1;
    if (rc == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY || rc == 0) return 0;
    return -2;
}

void tls_close(void *ctx) {
    if (!ctx) return;
    TlsCtx *t = (TlsCtx *)ctx;
    t->closed = 1;
    mbedtls_ssl_close_notify(&t->ssl);
    mbedtls_x509_crt_free(&t->cacert);
    mbedtls_ssl_free(&t->ssl);
    mbedtls_ssl_config_free(&t->conf);
    free(t);
}

/* =========================== DTLS 1.2 + DTLS-SRTP =========================== */

#define DTLS_OUT_MAX_PKT 2048
#define DTLS_OUT_QUEUE 24

typedef struct {
    mbedtls_ssl_context ssl;
    mbedtls_ssl_config conf;
    mbedtls_x509_crt cert;
    mbedtls_pk_context pkey;
    mbedtls_entropy_context entropy;
    mbedtls_ctr_drbg_context drbg;

    /* Pure memory BIO input queue (single datagram per step). */
    const unsigned char *in_ptr;
    int in_len;
    int in_pos;

    /* Pure memory BIO output queue. */
    unsigned char *out_buf;
    int out_cap;
    int *out_lens;
    int out_max_pkts;
    int out_count;
    int out_offset;

    /* Custom millisecond timer. */
    uint32_t now_ms;
    uint32_t timer_start;
    uint32_t timer_int;
    uint32_t timer_fin;

    /* Exported TLS key material for RFC 5764 SRTP derivation. */
    int has_keys;
    unsigned char master_secret[48];
    unsigned char randbytes[64];
    mbedtls_tls_prf_types tls_prf_type;

    int started;
    int handshake_done;
    int fp_verified;
    int is_client;
} DtlsCtx;

static void dtls_set_timer(void *ctx, uint32_t int_ms, uint32_t fin_ms) {
    DtlsCtx *d = (DtlsCtx *)ctx;
    d->timer_int = int_ms;
    d->timer_fin = fin_ms;
    if (fin_ms != 0) d->timer_start = d->now_ms;
}

static int dtls_get_timer(void *ctx) {
    DtlsCtx *d = (DtlsCtx *)ctx;
    if (d->timer_fin == 0) return -1;
    uint32_t elapsed = d->now_ms - d->timer_start;
    if (elapsed >= d->timer_fin) return 2;
    if (elapsed >= d->timer_int) return 1;
    return 0;
}

static int dtls_bio_send(void *ctx, const unsigned char *buf, size_t len) {
    DtlsCtx *d = (DtlsCtx *)ctx;
    if (!d->out_buf || !d->out_lens || d->out_count >= d->out_max_pkts) {
        return MBEDTLS_ERR_SSL_WANT_WRITE;
    }
    if (d->out_offset + (int)len > d->out_cap) {
        return MBEDTLS_ERR_SSL_WANT_WRITE;
    }
    memcpy(d->out_buf + d->out_offset, buf, len);
    d->out_lens[d->out_count++] = (int)len;
    d->out_offset += (int)len;
    return (int)len;
}

static int dtls_bio_recv(void *ctx, unsigned char *buf, size_t len) {
    DtlsCtx *d = (DtlsCtx *)ctx;
    if (!d->in_ptr || d->in_pos >= d->in_len) {
        return MBEDTLS_ERR_SSL_WANT_READ;
    }
    int avail = d->in_len - d->in_pos;
    int take = (int)len < avail ? (int)len : avail;
    memcpy(buf, d->in_ptr + d->in_pos, (size_t)take);
    /* Consume the full datagram (UDP semantics). */
    d->in_pos = d->in_len;
    return take;
}

static void dtls_export_keys_cb(void *p_expkey,
                                mbedtls_ssl_key_export_type type,
                                const unsigned char *secret,
                                size_t secret_len,
                                const unsigned char client_random[32],
                                const unsigned char server_random[32],
                                mbedtls_tls_prf_types tls_prf_type) {
    (void)type;
    DtlsCtx *d = (DtlsCtx *)p_expkey;
    if (secret_len == 48) {
        memcpy(d->master_secret, secret, 48);
        memcpy(d->randbytes, client_random, 32);
        memcpy(d->randbytes + 32, server_random, 32);
        d->tls_prf_type = tls_prf_type;
        d->has_keys = 1;
    }
}

static void format_sha256_fp(const unsigned char *der, size_t der_len, char *out, int cap) {
    unsigned char hash[32];
    mbedtls_sha256(der, der_len, hash, 0);
    static const char hex[] = "0123456789ABCDEF";
    int pos = 0;
    for (int i = 0; i < 32 && pos + 3 < cap; i++) {
        if (i > 0) out[pos++] = ':';
        out[pos++] = hex[(hash[i] >> 4) & 0xf];
        out[pos++] = hex[hash[i] & 0xf];
    }
    if (pos < cap) out[pos] = 0;
}

static int verify_fp_match(const char *a, const char *b) {
    if (!a || !b || !*a || !*b) return 0;
    /* Compare hex digits ignoring colons/case. */
    const char *pa = a, *pb = b;
    for (;;) {
        while (*pa == ':' || *pa == ' ') pa++;
        while (*pb == ':' || *pb == ' ') pb++;
        if (*pa == 0 && *pb == 0) return 1;
        if (*pa == 0 || *pb == 0) return 0;
        if (toupper((unsigned char)*pa) != toupper((unsigned char)*pb)) return 0;
        pa++;
        pb++;
    }
}

/* Generate ephemeral ECDSA P-256 keypair and self-signed X.509 cert for DTLS-SRTP. */
void *dtls_new(char *out_fp_buf, int out_fp_cap) {
    if (!out_fp_buf || out_fp_cap < 96) return NULL;
    if (ps4_crypto_init() != 0) return NULL;

    DtlsCtx *d = (DtlsCtx *)calloc(1, sizeof(DtlsCtx));
    if (!d) return NULL;
    mbedtls_ssl_init(&d->ssl);
    mbedtls_ssl_config_init(&d->conf);
    mbedtls_x509_crt_init(&d->cert);
    mbedtls_pk_init(&d->pkey);
    mbedtls_entropy_init(&d->entropy);
    mbedtls_ctr_drbg_init(&d->drbg);

    mbedtls_x509write_cert crt;
    mbedtls_x509write_crt_init(&crt);
    unsigned char der[1024];

    const unsigned char pers[] = "crownsoid-dtls-srtp";
    if (mbedtls_ctr_drbg_seed(&d->drbg, mbedtls_entropy_func, &d->entropy,
                              pers, sizeof(pers) - 1) != 0) goto fail;

    if (mbedtls_pk_setup(&d->pkey, mbedtls_pk_info_from_type(MBEDTLS_PK_ECKEY)) != 0) goto fail;
    if (mbedtls_ecp_gen_key(MBEDTLS_ECP_DP_SECP256R1, mbedtls_pk_ec(d->pkey),
                            mbedtls_ctr_drbg_random, &d->drbg) != 0) goto fail;

    mbedtls_x509write_crt_set_version(&crt, MBEDTLS_X509_CRT_VERSION_3);
    mbedtls_x509write_crt_set_md_alg(&crt, MBEDTLS_MD_SHA256);
    mbedtls_x509write_crt_set_subject_key(&crt, &d->pkey);
    mbedtls_x509write_crt_set_issuer_key(&crt, &d->pkey);
    if (mbedtls_x509write_crt_set_subject_name(&crt, "CN=Crownsoid") != 0) goto fail;
    if (mbedtls_x509write_crt_set_issuer_name(&crt, "CN=Crownsoid") != 0) goto fail;

    unsigned char serial[8];
    if (mbedtls_ctr_drbg_random(&d->drbg, serial, sizeof(serial)) != 0) goto fail;
    serial[0] &= 0x7f;
    if (serial[0] == 0) serial[0] = 1;
    if (mbedtls_x509write_crt_set_serial_raw(&crt, serial, sizeof(serial)) != 0) goto fail;

    if (mbedtls_x509write_crt_set_validity(&crt, "20200101000000", "20351231235959") != 0) goto fail;
    if (mbedtls_x509write_crt_set_basic_constraints(&crt, 0, -1) != 0) goto fail;

    int der_len = mbedtls_x509write_crt_der(&crt, der, sizeof(der),
                                             mbedtls_ctr_drbg_random, &d->drbg);
    if (der_len <= 0) goto fail;

    const unsigned char *cert_start = der + sizeof(der) - der_len;
    if (mbedtls_x509_crt_parse_der(&d->cert, cert_start, (size_t)der_len) != 0) goto fail;
    format_sha256_fp(cert_start, (size_t)der_len, out_fp_buf, out_fp_cap);
    mbedtls_x509write_crt_free(&crt);
    return d;

fail:
    mbedtls_x509write_crt_free(&crt);
    mbedtls_x509_crt_free(&d->cert);
    mbedtls_pk_free(&d->pkey);
    mbedtls_ssl_free(&d->ssl);
    mbedtls_ssl_config_free(&d->conf);
    mbedtls_ctr_drbg_free(&d->drbg);
    mbedtls_entropy_free(&d->entropy);
    free(d);
    return NULL;
}

int dtls_start(void *ctx, int is_client, uint32_t now_ms) {
    if (!ctx) return -1;
    DtlsCtx *d = (DtlsCtx *)ctx;
    if (d->started) return 0;

    d->is_client = is_client ? 1 : 0;
    d->now_ms = now_ms;
    d->timer_fin = 0;

    if (mbedtls_ssl_config_defaults(&d->conf,
                                    d->is_client ? MBEDTLS_SSL_IS_CLIENT : MBEDTLS_SSL_IS_SERVER,
                                    MBEDTLS_SSL_TRANSPORT_DATAGRAM,
                                    MBEDTLS_SSL_PRESET_DEFAULT) != 0) return -2;

    /* WebRTC authenticates self-signed peer certs by SDP SHA-256 fingerprint. */
    mbedtls_ssl_conf_authmode(&d->conf, MBEDTLS_SSL_VERIFY_OPTIONAL);
    mbedtls_ssl_conf_rng(&d->conf, mbedtls_ctr_drbg_random, &d->drbg);
    mbedtls_ssl_conf_handshake_timeout(&d->conf, 400, 8000);

    if (mbedtls_ssl_conf_own_cert(&d->conf, &d->cert, &d->pkey) != 0) return -3;

    /* Disable HelloVerifyRequest cookies in server mode since ICE already verified peer. */
    if (!d->is_client) {
        mbedtls_ssl_conf_dtls_cookies(&d->conf, NULL, NULL, NULL);
    }

    static const mbedtls_ssl_srtp_profile srtp_profiles[] = {
        MBEDTLS_TLS_SRTP_AES128_CM_HMAC_SHA1_80,
        MBEDTLS_TLS_SRTP_UNSET,
    };
    if (mbedtls_ssl_conf_dtls_srtp_protection_profiles(&d->conf, srtp_profiles) != 0) return -4;

    if (mbedtls_ssl_setup(&d->ssl, &d->conf) != 0) return -5;
    mbedtls_ssl_set_export_keys_cb(&d->ssl, dtls_export_keys_cb, d);
    mbedtls_ssl_set_timer_cb(&d->ssl, d, dtls_set_timer, dtls_get_timer);
    mbedtls_ssl_set_bio(&d->ssl, d, dtls_bio_send, dtls_bio_recv, NULL);
    mbedtls_ssl_set_mtu(&d->ssl, 1200);
    d->started = 1;
    return 0;
}

/* Returns: 1 handshake complete & fingerprint verified, 0 in progress, -3 fp mismatch, <0 error. */
int dtls_step(void *ctx, uint32_t now_ms,
              const unsigned char *in_pkt, int in_len,
              unsigned char *out_pkts, int out_cap,
              int *out_lens, int max_pkts, int *out_count,
              const char *expected_fp) {
    if (!ctx || !out_count) return -1;
    DtlsCtx *d = (DtlsCtx *)ctx;
    *out_count = 0;
    if (!d->started) return -2;

    d->now_ms = now_ms;
    d->in_ptr = (in_len > 0) ? in_pkt : NULL;
    d->in_len = (in_len > 0) ? in_len : 0;
    d->in_pos = 0;

    d->out_buf = out_pkts;
    d->out_cap = out_cap;
    d->out_lens = out_lens;
    d->out_max_pkts = max_pkts;
    d->out_count = 0;
    d->out_offset = 0;

    if (d->handshake_done) {
        /* If peer sends a DTLS alert or close notify, consume without error. */
        if (in_len > 0) {
            unsigned char tmp[256];
            int rc = mbedtls_ssl_read(&d->ssl, tmp, sizeof(tmp));
            *out_count = d->out_count;
            if (rc == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY) return -10;
        }
        return d->fp_verified ? 1 : -3;
    }

    int rc = mbedtls_ssl_handshake(&d->ssl);
    *out_count = d->out_count;

    if (rc == 0) {
        d->handshake_done = 1;
        const mbedtls_x509_crt *peer = mbedtls_ssl_get_peer_cert(&d->ssl);
        if (!peer || peer->raw.len == 0) return -3;
        char peer_fp[128] = {0};
        format_sha256_fp(peer->raw.p, peer->raw.len, peer_fp, sizeof(peer_fp));
        if (!verify_fp_match(peer_fp, expected_fp)) return -3;
        d->fp_verified = 1;
        return 1;
    }
    if (rc == MBEDTLS_ERR_SSL_WANT_READ || rc == MBEDTLS_ERR_SSL_WANT_WRITE ||
        rc == MBEDTLS_ERR_SSL_ASYNC_IN_PROGRESS || rc == MBEDTLS_ERR_SSL_CRYPTO_IN_PROGRESS) {
        return 0;
    }
    return rc < 0 ? rc : -4;
}

/* Exports SRTP key material: profile 1 => 60 bytes (AES128_CM_HMAC_SHA1_80),
 * profile 7 => 56 bytes (AEAD_AES_128_GCM). Returns material length or <0. */
int dtls_export_srtp(void *ctx, unsigned char *out_mat, int mat_cap, int *out_profile) {
    if (!ctx || !out_mat || !out_profile) return -1;
    DtlsCtx *d = (DtlsCtx *)ctx;
    if (!d->handshake_done || !d->fp_verified || !d->has_keys) return -2;

    mbedtls_dtls_srtp_info info;
    mbedtls_ssl_get_dtls_srtp_negotiation_result(&d->ssl, &info);
    int mat_len = 0;
    int profile_id = 0;
    if (info.MBEDTLS_PRIVATE(mki_len) != 0) return -3;
    if (info.MBEDTLS_PRIVATE(chosen_dtls_srtp_profile) == MBEDTLS_TLS_SRTP_AES128_CM_HMAC_SHA1_80) {
        mat_len = 60; /* 16 + 16 + 14 + 14 */
        profile_id = 1;
    } else {
        return -4;
    }
    if (mat_cap < mat_len) return -5;

    const char label[] = "EXTRACTOR-dtls_srtp";
    int rc = mbedtls_ssl_tls_prf(d->tls_prf_type,
                                 d->master_secret, sizeof(d->master_secret),
                                 label,
                                 d->randbytes, sizeof(d->randbytes),
                                 out_mat, (size_t)mat_len);
    if (rc != 0) return -6;
    *out_profile = profile_id;
    return mat_len;
}

void dtls_free(void *ctx) {
    if (!ctx) return;
    DtlsCtx *d = (DtlsCtx *)ctx;
    memset(d->master_secret, 0, sizeof(d->master_secret));
    memset(d->randbytes, 0, sizeof(d->randbytes));
    mbedtls_x509_crt_free(&d->cert);
    mbedtls_pk_free(&d->pkey);
    mbedtls_ssl_free(&d->ssl);
    mbedtls_ssl_config_free(&d->conf);
    mbedtls_ctr_drbg_free(&d->drbg);
    mbedtls_entropy_free(&d->entropy);
    free(d);
}

/* =========================== CRYPTO PRIMITIVES =========================== */

void crypto_sha1(const unsigned char *in, size_t len, unsigned char out[20]) {
    mbedtls_sha1(in, len, out);
}

void crypto_hmac_sha1(const unsigned char *key, size_t klen,
                      const unsigned char *in, size_t len, unsigned char out[20]) {
    const mbedtls_md_info_t *info = mbedtls_md_info_from_type(MBEDTLS_MD_SHA1);
    mbedtls_md_hmac(info, key, klen, in, len, out);
}

void crypto_aes128_ecb(const unsigned char key[16], const unsigned char in[16], unsigned char out[16]) {
    mbedtls_aes_context aes;
    mbedtls_aes_init(&aes);
    mbedtls_aes_setkey_enc(&aes, key, 128);
    mbedtls_aes_crypt_ecb(&aes, MBEDTLS_AES_ENCRYPT, in, out);
    mbedtls_aes_free(&aes);
}

int crypto_aes128_gcm_dec(const unsigned char key[16], const unsigned char iv[12],
                          const unsigned char *aad, size_t aad_len,
                          const unsigned char *ct, size_t ct_len,
                          const unsigned char tag[16], unsigned char *pt) {
    mbedtls_gcm_context gcm;
    mbedtls_gcm_init(&gcm);
    int rc = mbedtls_gcm_setkey(&gcm, MBEDTLS_CIPHER_ID_AES, key, 128);
    if (rc == 0) {
        rc = mbedtls_gcm_auth_decrypt(&gcm, ct_len, iv, 12, aad, aad_len, tag, 16, ct, pt);
    }
    mbedtls_gcm_free(&gcm);
    return rc == 0 ? 0 : -1;
}

int crypto_aes128_gcm_enc(const unsigned char key[16], const unsigned char iv[12],
                          const unsigned char *aad, size_t aad_len,
                          const unsigned char *pt, size_t pt_len,
                          unsigned char *ct, unsigned char tag[16]) {
    mbedtls_gcm_context gcm;
    mbedtls_gcm_init(&gcm);
    int rc = mbedtls_gcm_setkey(&gcm, MBEDTLS_CIPHER_ID_AES, key, 128);
    if (rc == 0) {
        rc = mbedtls_gcm_crypt_and_tag(&gcm, MBEDTLS_GCM_ENCRYPT, pt_len, iv, 12,
                                       aad, aad_len, pt, ct, 16, tag);
    }
    mbedtls_gcm_free(&gcm);
    return rc == 0 ? 0 : -1;
}
