/* Native C ABI wrappers for OpenH264 (H.264 decoder), libopus (Opus decoder),
 * and SSE2-accelerated I420/NV12 -> RGB32 conversion with fused direct scaling. */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <emmintrin.h>
#include <wels/codec_api.h>
#include <opus.h>

static inline uint8_t clamp8(int v) {
    return (uint8_t)(v < 0 ? 0 : (v > 255 ? 255 : v));
}

static inline void convert_row_sse2(const uint8_t *yr, const uint8_t *ur, const uint8_t *vr,
                                    int src_w, int is_nv12, uint32_t *dst,
                                    int rshift, int gshift, int bshift) {
    int ashift = 48 - rshift - gshift - bshift;
    if (ashift < 0 || ashift > 24 || (ashift & 7) != 0) ashift = 24;
    const uint32_t alpha = 0xffu << ashift;
    const int fast_bgra = (rshift == 16 && gshift == 8 && bshift == 0);
    const int uv_step = is_nv12 ? 2 : 1;

    int x = 0;
    if (fast_bgra) {
        const __m128i zero = _mm_setzero_si128();
        const __m128i c16 = _mm_set1_epi16(16);
        const __m128i c128 = _mm_set1_epi16(128);
        const __m128i k_y = _mm_set1_epi32(298);
        const __m128i k_rv = _mm_set1_epi32(409);
        const __m128i k_gu = _mm_set1_epi32(-100);
        const __m128i k_gv = _mm_set1_epi32(-208);
        const __m128i k_bu = _mm_set1_epi32(516);
        const __m128i k_round = _mm_set1_epi32(128);
        const __m128i alpha_vec = _mm_set1_epi32((int)alpha);

        for (; x + 8 <= src_w; x += 8) {
            __m128i y8 = _mm_loadl_epi64((const __m128i *)(yr + x));
            __m128i y16 = _mm_max_epi16(_mm_sub_epi16(_mm_unpacklo_epi8(y8, zero), c16), zero);

            /* Load 4 U and 4 V samples and duplicate each horizontally to 8 samples. */
            int hx = x >> 1;
            int16_t ub[8], vb[8];
            if (is_nv12) {
                const uint8_t *uv = ur + hx * 2;
                int u0 = uv[0] - 128, v0 = uv[1] - 128;
                int u1 = uv[2] - 128, v1 = uv[3] - 128;
                int u2 = uv[4] - 128, v2 = uv[5] - 128;
                int u3 = uv[6] - 128, v3 = uv[7] - 128;
                ub[0] = ub[1] = (int16_t)u0; vb[0] = vb[1] = (int16_t)v0;
                ub[2] = ub[3] = (int16_t)u1; vb[2] = vb[3] = (int16_t)v1;
                ub[4] = ub[5] = (int16_t)u2; vb[4] = vb[5] = (int16_t)v2;
                ub[6] = ub[7] = (int16_t)u3; vb[6] = vb[7] = (int16_t)v3;
            } else {
                int u0 = ur[hx] - 128, v0 = vr[hx] - 128;
                int u1 = ur[hx + 1] - 128, v1 = vr[hx + 1] - 128;
                int u2 = ur[hx + 2] - 128, v2 = vr[hx + 2] - 128;
                int u3 = ur[hx + 3] - 128, v3 = vr[hx + 3] - 128;
                ub[0] = ub[1] = (int16_t)u0; vb[0] = vb[1] = (int16_t)v0;
                ub[2] = ub[3] = (int16_t)u1; vb[2] = vb[3] = (int16_t)v1;
                ub[4] = ub[5] = (int16_t)u2; vb[4] = vb[5] = (int16_t)v2;
                ub[6] = ub[7] = (int16_t)u3; vb[6] = vb[7] = (int16_t)v3;
            }
            (void)c128;
            __m128i u16 = _mm_loadu_si128((const __m128i *)ub);
            __m128i v16 = _mm_loadu_si128((const __m128i *)vb);

            /* Exact 32-bit products using _mm_mullo_epi16 + _mm_mulhi_epi16 recombined into epi32. */
            #define MUL32(a16, b16_vec) _mm_unpacklo_epi16(_mm_mullo_epi16(a16, b16_vec), _mm_mulhi_epi16(a16, b16_vec))
            #define MUL32_HI(a16, b16_vec) _mm_unpackhi_epi16(_mm_mullo_epi16(a16, b16_vec), _mm_mulhi_epi16(a16, b16_vec))
            const __m128i c298 = _mm_set1_epi16(298);
            const __m128i c409 = _mm_set1_epi16(409);
            const __m128i cn100 = _mm_set1_epi16(-100);
            const __m128i cn208 = _mm_set1_epi16(-208);
            const __m128i c516 = _mm_set1_epi16(516);
            (void)c128; (void)k_y; (void)k_rv; (void)k_gu; (void)k_gv; (void)k_bu;

            __m128i y298_lo = _mm_add_epi32(MUL32(y16, c298), k_round);
            __m128i y298_hi = _mm_add_epi32(MUL32_HI(y16, c298), k_round);

            __m128i rl = _mm_srai_epi32(_mm_add_epi32(y298_lo, MUL32(v16, c409)), 8);
            __m128i rh = _mm_srai_epi32(_mm_add_epi32(y298_hi, MUL32_HI(v16, c409)), 8);
            __m128i gl = _mm_srai_epi32(_mm_add_epi32(y298_lo, _mm_add_epi32(MUL32(u16, cn100), MUL32(v16, cn208))), 8);
            __m128i gh = _mm_srai_epi32(_mm_add_epi32(y298_hi, _mm_add_epi32(MUL32_HI(u16, cn100), MUL32_HI(v16, cn208))), 8);
            __m128i bl = _mm_srai_epi32(_mm_add_epi32(y298_lo, MUL32(u16, c516)), 8);
            __m128i bh = _mm_srai_epi32(_mm_add_epi32(y298_hi, MUL32_HI(u16, c516)), 8);

            #undef MUL32
            #undef MUL32_HI

            __m128i r8 = _mm_packus_epi16(_mm_packs_epi32(rl, rh), zero);
            __m128i g8 = _mm_packus_epi16(_mm_packs_epi32(gl, gh), zero);
            __m128i b8 = _mm_packus_epi16(_mm_packs_epi32(bl, bh), zero);

            __m128i bg = _mm_unpacklo_epi8(b8, g8);
            __m128i ra = _mm_unpacklo_epi8(r8, _mm_set1_epi8((char)0xff));
            __m128i p0 = _mm_unpacklo_epi16(bg, ra);
            __m128i p1 = _mm_unpackhi_epi16(bg, ra);
            (void)alpha_vec;
            _mm_storeu_si128((__m128i *)(dst + x), p0);
            _mm_storeu_si128((__m128i *)(dst + x + 4), p1);
        }
    }

    for (; x < src_w; x++) {
        int c = (int)yr[x] - 16;
        if (c < 0) c = 0;
        int hx = x >> 1;
        int d = (int)(is_nv12 ? ur[hx * uv_step] : ur[hx]) - 128;
        int e = (int)(is_nv12 ? ur[hx * uv_step + 1] : vr[hx]) - 128;
        int y298 = 298 * c + 128;
        int r = clamp8((y298 + 409 * e) >> 8);
        int g = clamp8((y298 - 100 * d - 208 * e) >> 8);
        int b = clamp8((y298 + 516 * d) >> 8);
        dst[x] = alpha | ((uint32_t)r << rshift) | ((uint32_t)g << gshift) | ((uint32_t)b << bshift);
    }
}

static inline void expand_row_2_to_3(const uint32_t *src, int src_w, uint32_t *dst) {
    int i = 0, o = 0;
    for (; i + 1 < src_w; i += 2, o += 3) {
        uint32_t a = src[i];
        uint32_t b = src[i + 1];
        dst[o] = a;
        dst[o + 1] = a;
        dst[o + 2] = b;
    }
    if (i < src_w) dst[o] = src[i];
}

static int yuv_to_rgb32_scaled_impl(const uint8_t *y, int y_stride,
                                    const uint8_t *u_or_uv, const uint8_t *v_or_null,
                                    int uv_stride, int src_w, int src_h, int is_nv12,
                                    uint32_t *dst, int dst_w, int dst_h,
                                    int rshift, int gshift, int bshift) {
    if (!y || !u_or_uv || (!is_nv12 && !v_or_null) || !dst) return -1;
    if (src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0) return -1;
    if (src_w > 1920 || src_h > 1088) return -2;

    if (src_w == dst_w && src_h == dst_h) {
        for (int row = 0; row < src_h; row++) {
            const uint8_t *yr = y + row * y_stride;
            const uint8_t *ur = u_or_uv + (row >> 1) * uv_stride;
            const uint8_t *vr = is_nv12 ? nullptr : (v_or_null + (row >> 1) * uv_stride);
            convert_row_sse2(yr, ur, vr, src_w, is_nv12, dst + row * dst_w, rshift, gshift, bshift);
        }
        return 1;
    }

    /* Compute letterboxed fit inside dst_w x dst_h. */
    int ox = 0, oy = 0, fw = dst_w, fh = dst_h;
    if ((int64_t)src_w * dst_h > (int64_t)src_h * dst_w) {
        fh = (int)((int64_t)src_h * dst_w / src_w);
        oy = (dst_h - fh) / 2;
    } else if ((int64_t)src_w * dst_h < (int64_t)src_h * dst_w) {
        fw = (int)((int64_t)src_w * dst_h / src_h);
        ox = (dst_w - fw) / 2;
    }
    if (ox > 0 || oy > 0) {
        memset(dst, 0, (size_t)dst_w * (size_t)dst_h * 4);
    }

    uint32_t *scratch = nullptr;
    int last_sy = -1;
    int fast_1280_1920 = (src_w == 1280 && fw == 1920);
    if (fw != src_w) {
        scratch = (uint32_t *)malloc((size_t)src_w * sizeof(uint32_t));
        if (!scratch) return -3;
    }

    for (int dy = 0; dy < fh; dy++) {
        int sy = (int)((int64_t)dy * src_h / fh);
        uint32_t *out = dst + (oy + dy) * dst_w + ox;
        if (sy == last_sy) {
            memcpy(out, dst + (oy + dy - 1) * dst_w + ox, (size_t)fw * 4);
            continue;
        }
        last_sy = sy;
        const uint8_t *yr = y + sy * y_stride;
        const uint8_t *ur = u_or_uv + (sy >> 1) * uv_stride;
        const uint8_t *vr = is_nv12 ? nullptr : (v_or_null + (sy >> 1) * uv_stride);
        if (fw == src_w) {
            convert_row_sse2(yr, ur, vr, src_w, is_nv12, out, rshift, gshift, bshift);
        } else {
            convert_row_sse2(yr, ur, vr, src_w, is_nv12, scratch, rshift, gshift, bshift);
            if (fast_1280_1920) {
                expand_row_2_to_3(scratch, 1280, out);
            } else {
                uint32_t step = (uint32_t)(((uint64_t)src_w << 16) / (uint32_t)fw);
                uint32_t acc = 0;
                for (int dx = 0; dx < fw; dx++) {
                    out[dx] = scratch[acc >> 16];
                    acc += step;
                }
            }
        }
    }
    free(scratch);
    return 1;
}

extern "C" int i420_to_rgb32_scaled(const uint8_t *y, int y_stride,
                                    const uint8_t *u, const uint8_t *v,
                                    int uv_stride, int src_w, int src_h,
                                    uint32_t *dst, int dst_w, int dst_h,
                                    int rshift, int gshift, int bshift) {
    return yuv_to_rgb32_scaled_impl(y, y_stride, u, v, uv_stride, src_w, src_h,
                                    0, dst, dst_w, dst_h, rshift, gshift, bshift);
}

extern "C" int nv12_to_rgb32_scaled(const uint8_t *y, int y_stride,
                                    const uint8_t *uv, int uv_stride,
                                    int src_w, int src_h,
                                    uint32_t *dst, int dst_w, int dst_h,
                                    int rshift, int gshift, int bshift) {
    return yuv_to_rgb32_scaled_impl(y, y_stride, uv, nullptr, uv_stride, src_w, src_h,
                                    1, dst, dst_w, dst_h, rshift, gshift, bshift);
}

struct H264Ctx {
    ISVCDecoder *dec;
    uint32_t *rgb;
    int cap_px;
};

extern "C" void *h264_open(int threads) {
    ISVCDecoder *dec = nullptr;
    if (WelsCreateDecoder(&dec) != 0 || !dec) return nullptr;

    SDecodingParam param;
    memset(&param, 0, sizeof(param));
    param.sVideoProperty.eVideoBsType = VIDEO_BITSTREAM_AVC;
    param.eEcActiveIdc = ERROR_CON_SLICE_COPY;
    param.bParseOnly = false;
    param.uiTargetDqLayer = 0xff;

    if (dec->Initialize(&param) != 0) {
        WelsDestroyDecoder(dec);
        return nullptr;
    }
    (void)threads;
    H264Ctx *ctx = (H264Ctx *)calloc(1, sizeof(H264Ctx));
    if (!ctx) {
        dec->Uninitialize();
        WelsDestroyDecoder(dec);
        return nullptr;
    }
    ctx->dec = dec;
    return ctx;
}

extern "C" int h264_decode_into(void *handle, const unsigned char *annexb, int len,
                                uint32_t *dst_rgb, int dst_w, int dst_h,
                                int *out_src_w, int *out_src_h,
                                int rshift, int gshift, int bshift) {
    if (!handle || !dst_rgb || dst_w <= 0 || dst_h <= 0) return -1;
    H264Ctx *ctx = (H264Ctx *)handle;

    unsigned char *planes[3] = {nullptr, nullptr, nullptr};
    SBufferInfo info;
    memset(&info, 0, sizeof(info));

    DECODING_STATE st = (!annexb || len <= 0)
        ? ctx->dec->FlushFrame(planes, &info)
        : ctx->dec->DecodeFrameNoDelay(annexb, len, planes, &info);
    if (st != dsErrorFree && info.iBufferStatus != 1) return -2;
    if (info.iBufferStatus != 1 || !planes[0] || !planes[1] || !planes[2]) return 0;

    int w = info.UsrData.sSystemBuffer.iWidth;
    int h = info.UsrData.sSystemBuffer.iHeight;
    int sy = info.UsrData.sSystemBuffer.iStride[0];
    int suv = info.UsrData.sSystemBuffer.iStride[1];
    if (w <= 0 || h <= 0 || w > 1920 || h > 1088) return -3;

    if (out_src_w) *out_src_w = w;
    if (out_src_h) *out_src_h = h;
    return i420_to_rgb32_scaled(planes[0], sy, planes[1], planes[2], suv,
                                w, h, dst_rgb, dst_w, dst_h, rshift, gshift, bshift);
}

extern "C" int h264_decode(void *handle, const unsigned char *annexb, int len,
                           unsigned char **out_px, int *out_w, int *out_h,
                           int rshift, int gshift, int bshift) {
    if (!handle || !out_px || !out_w || !out_h) return -1;
    H264Ctx *ctx = (H264Ctx *)handle;

    unsigned char *planes[3] = {nullptr, nullptr, nullptr};
    SBufferInfo info;
    memset(&info, 0, sizeof(info));

    DECODING_STATE st = (!annexb || len <= 0)
        ? ctx->dec->FlushFrame(planes, &info)
        : ctx->dec->DecodeFrameNoDelay(annexb, len, planes, &info);
    if (st != dsErrorFree && info.iBufferStatus != 1) return -2;
    if (info.iBufferStatus != 1 || !planes[0] || !planes[1] || !planes[2]) return 0;

    int w = info.UsrData.sSystemBuffer.iWidth;
    int h = info.UsrData.sSystemBuffer.iHeight;
    int sy = info.UsrData.sSystemBuffer.iStride[0];
    int suv = info.UsrData.sSystemBuffer.iStride[1];
    if (w <= 0 || h <= 0 || w > 1920 || h > 1088) return -3;

    int needed = w * h;
    if (needed > ctx->cap_px) {
        uint32_t *next = (uint32_t *)realloc(ctx->rgb, (size_t)needed * sizeof(uint32_t));
        if (!next) return -4;
        ctx->rgb = next;
        ctx->cap_px = needed;
    }

    int rc = i420_to_rgb32_scaled(planes[0], sy, planes[1], planes[2], suv,
                                  w, h, ctx->rgb, w, h, rshift, gshift, bshift);
    if (rc != 1) return rc;
    *out_px = (unsigned char *)ctx->rgb;
    *out_w = w;
    *out_h = h;
    return 1;
}

extern "C" void h264_close(void *handle) {
    if (!handle) return;
    H264Ctx *ctx = (H264Ctx *)handle;
    if (ctx->dec) {
        ctx->dec->Uninitialize();
        WelsDestroyDecoder(ctx->dec);
    }
    free(ctx->rgb);
    free(ctx);
}

extern "C" void *opus_dec_open(void) {
    int err = 0;
    OpusDecoder *dec = opus_decoder_create(48000, 2, &err);
    return err == OPUS_OK ? dec : nullptr;
}

extern "C" int opus_dec_frame(void *handle, const unsigned char *pkt, int len,
                              int16_t *pcm, int max_frames, int fec) {
    if (!handle || !pcm || max_frames <= 0) return -1;
    OpusDecoder *dec = (OpusDecoder *)handle;
    int frames = opus_decode(dec, pkt, (opus_int32)len, pcm, max_frames, fec);
    return frames > 0 ? frames * 2 : frames;
}

extern "C" void opus_dec_close(void *handle) {
    if (handle) opus_decoder_destroy((OpusDecoder *)handle);
}
