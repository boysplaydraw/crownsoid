/* PS4 native hardware H.264 decoder via libSceVideodec2.
 * Structure layouts & call sequence verified against OpenNOW-PS4 & shadPS4 videodec2.h:
 * - Loads ORBIS_SYSMODULE_VIDEODEC2 (0x00CF) + allocates compute queue via libSceGnmDriver.
 * - Uses resourceType = 1 (AVC), cpuAffinity = 0x3f, cpuPriority = 490.
 * - Copies Annex-B AU into DirectMemory input buffer & flushes CPU cache before reading NV12.
 * - Falls back cleanly to OpenH264 in media.c if anything refuses on a given firmware. */
#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

#define VD2_SYSMODULE_VIDEODEC2  0x00CF
#define VD2_RES_AVC_DEFAULT      1u
#define VD2_CODEC_AVC            1u
#define VD2_MEM_WB_ONION         0
#define VD2_MEM_WC_GARLIC        3
#define VD2_PROT_CPU_RW          3
#define VD2_PROT_CPU_WRITE_GPU_RW 0x32
#define VD2_PROT_CPU_GPU_RW      0x33
#define VD2_FRAME_COUNT          4
#define VD2_INPUT_CAP            (2 * 1024 * 1024)

typedef struct {
    uint64_t size;
    uint16_t pipeId, queueId;
    uint8_t  checkMemoryType, reserved0;
    uint16_t reserved1;
} Ps4Vd2ComputeConfig;
_Static_assert(sizeof(Ps4Vd2ComputeConfig) == 0x10, "Ps4Vd2ComputeConfig size");

typedef struct {
    uint64_t size, cpuGpuSize;
    void    *cpuGpu;
} Ps4Vd2ComputeMemory;
_Static_assert(sizeof(Ps4Vd2ComputeMemory) == 0x18, "Ps4Vd2ComputeMemory size");

typedef struct {
    uint64_t size;
    uint32_t resourceType, codecType, profile, maxLevel;
    int32_t  maxWidth, maxHeight, maxDpbFrames;
    uint32_t pipelineDepth;
    uint64_t computeQueue, cpuAffinity;
    int32_t  cpuPriority;
    uint8_t  optimizeProgressive, checkMemoryType, reserved0, reserved1;
    void    *extra;
} Ps4Vd2Config;
_Static_assert(sizeof(Ps4Vd2Config) == 0x48, "Ps4Vd2Config size");

typedef struct {
    uint64_t size, cpuSize;
    void    *cpu;
    uint64_t gpuSize;
    void    *gpu;
    uint64_t cpuGpuSize;
    void    *cpuGpu;
    uint64_t maxFrameSize;
    uint32_t frameAlignment, reserved;
} Ps4Vd2Mem;
_Static_assert(sizeof(Ps4Vd2Mem) == 0x48, "Ps4Vd2Mem size");

typedef struct {
    uint64_t size;
    void    *au;
    uint64_t auSize, pts, dts, attached;
} Ps4Vd2Input;
_Static_assert(sizeof(Ps4Vd2Input) == 0x30, "Ps4Vd2Input size");

typedef struct {
    uint64_t size;
    void    *buffer;
    uint64_t bufferSize;
    uint8_t  accepted, pad[7];
} Ps4Vd2Frame;
_Static_assert(sizeof(Ps4Vd2Frame) == 0x20, "Ps4Vd2Frame size");

typedef struct {
    uint64_t size;
    uint8_t  valid, error, pictureCount, padding;
    uint32_t codec, width, pitch, height, reserved;
    void    *buffer;
    uint64_t bufferSize;
    uint32_t frameFormat, pitchBytes;
} Ps4Vd2Output;
_Static_assert(sizeof(Ps4Vd2Output) == 0x38, "Ps4Vd2Output size");

extern int32_t sceSysmoduleLoadModule(uint16_t id);
extern int32_t sceVideodec2QueryComputeMemoryInfo(Ps4Vd2ComputeMemory *);
extern int32_t sceVideodec2AllocateComputeQueue(const Ps4Vd2ComputeConfig *, const Ps4Vd2ComputeMemory *, void **);
extern int32_t sceVideodec2ReleaseComputeQueue(void *);
extern int32_t sceVideodec2QueryDecoderMemoryInfo(const Ps4Vd2Config *, Ps4Vd2Mem *);
extern int32_t sceVideodec2CreateDecoder(const Ps4Vd2Config *, const Ps4Vd2Mem *, void **);
extern int32_t sceVideodec2DeleteDecoder(void *);
extern int32_t sceVideodec2Decode(void *, Ps4Vd2Input *, Ps4Vd2Frame *, Ps4Vd2Output *);
extern int32_t sceGnmSubmitDone(void);

extern int64_t sceKernelGetDirectMemorySize(void);
extern int32_t sceKernelAllocateDirectMemory(int64_t start, int64_t end, size_t len, size_t align, int mem_type, int64_t *phys_out);
extern int32_t sceKernelMapDirectMemory(void **addr, size_t len, int prot, int flags, int64_t phys, size_t align);
extern int32_t sceKernelReleaseDirectMemory(int64_t phys, size_t len);
extern int32_t sceKernelMapNamedFlexibleMemory(void **addr, size_t len, int prot, int flags, const char *name);
extern int32_t sceKernelMunmap(void *addr, size_t len);

extern int nv12_to_rgb32_scaled(const uint8_t *y, int y_stride,
                                const uint8_t *uv, int uv_stride,
                                int src_w, int src_h,
                                uint32_t *dst, int dst_w, int dst_h,
                                int rshift, int gshift, int bshift);

extern uint32_t ticks(void);
static int g_hwdec_gnm_used = 0;
static int g_gnm_in_call = 0;
static uint32_t g_last_gnm_submit = 0;

void ps4_hwdec_frame_done(void) {
    if (!__atomic_load_n(&g_hwdec_gnm_used, __ATOMIC_ACQUIRE)) return;
    __atomic_fetch_add(&g_gnm_in_call, 1, __ATOMIC_ACQ_REL);
    if (__atomic_load_n(&g_hwdec_gnm_used, __ATOMIC_ACQUIRE)) {
        sceGnmSubmitDone();
        __atomic_store_n(&g_last_gnm_submit, ticks(), __ATOMIC_RELEASE);
    }
    __atomic_fetch_sub(&g_gnm_in_call, 1, __ATOMIC_RELEASE);
}

void ps4_hwdec_poll_submit(void) {
    if (!__atomic_load_n(&g_hwdec_gnm_used, __ATOMIC_ACQUIRE)) return;
    uint32_t now = ticks();
    uint32_t last = __atomic_load_n(&g_last_gnm_submit, __ATOMIC_ACQUIRE);
    if ((uint32_t)(now - last) < 4u) return;
    __atomic_fetch_add(&g_gnm_in_call, 1, __ATOMIC_ACQ_REL);
    if (__atomic_load_n(&g_hwdec_gnm_used, __ATOMIC_ACQUIRE)) {
        sceGnmSubmitDone();
        __atomic_store_n(&g_last_gnm_submit, now, __ATOMIC_RELEASE);
    }
    __atomic_fetch_sub(&g_gnm_in_call, 1, __ATOMIC_RELEASE);
}

typedef struct {
    int64_t phys;
    void   *addr;
    size_t  size;
} DmemBlock;

typedef struct {
    void     *queue;
    void     *dec;
    void     *cpu_mem;
    size_t    cpu_size;
    DmemBlock compute_mem;
    DmemBlock gpu_mem;
    DmemBlock cpugpu_mem;
    DmemBlock input_mem;
    DmemBlock frames[VD2_FRAME_COUNT];
    int       frame_idx;
    uint64_t  pts;
} Ps4HwDec;

static size_t align_up(size_t v, size_t a) {
    if (a < 16) a = 16;
    return (v + a - 1) & ~(a - 1);
}

static void flush_lines(const void *at, size_t bytes) {
    const uint8_t *p = (const uint8_t *)at;
    for (size_t n = 0; n < bytes; n += 64) {
        __builtin_ia32_clflush(p + n);
    }
    __builtin_ia32_mfence();
}

static int dmem_alloc(DmemBlock *b, size_t size, size_t align, int mem_type, int prot) {
    memset(b, 0, sizeof(*b));
    if (size == 0) return 0;
    size_t a = align < 0x4000 ? 0x4000 : align;
    size_t s = align_up(size, a);
    int64_t limit = sceKernelGetDirectMemorySize();
    if (limit <= 0) return -1;
    if (sceKernelAllocateDirectMemory(0, limit, s, a, mem_type, &b->phys) < 0) return -1;
    if (sceKernelMapDirectMemory(&b->addr, s, prot, 0, b->phys, a) < 0 || !b->addr) {
        sceKernelReleaseDirectMemory(b->phys, s);
        memset(b, 0, sizeof(*b));
        return -1;
    }
    b->size = s;
    return 0;
}

static void dmem_free(DmemBlock *b) {
    if (b->addr && b->size) sceKernelMunmap(b->addr, b->size);
    if (b->size) sceKernelReleaseDirectMemory(b->phys, b->size);
    memset(b, 0, sizeof(*b));
}

void ps4_hwdec_close(void *handle) {
    if (!handle) return;
    Ps4HwDec *h = (Ps4HwDec *)handle;
    __atomic_store_n(&g_hwdec_gnm_used, 0, __ATOMIC_RELEASE);
    while (__atomic_load_n(&g_gnm_in_call, __ATOMIC_ACQUIRE) > 0) {
        __builtin_ia32_pause();
    }
    if (h->dec || h->queue) {
        sceGnmSubmitDone();
    }
    if (h->dec) sceVideodec2DeleteDecoder(h->dec);
    for (int i = 0; i < VD2_FRAME_COUNT; i++) dmem_free(&h->frames[i]);
    dmem_free(&h->input_mem);
    dmem_free(&h->cpugpu_mem);
    dmem_free(&h->gpu_mem);
    if (h->cpu_mem && h->cpu_size) sceKernelMunmap(h->cpu_mem, h->cpu_size);
    if (h->queue) sceVideodec2ReleaseComputeQueue(h->queue);
    dmem_free(&h->compute_mem);
    free(h);
}

void *ps4_hwdec_open(int high_res) {
    if (sceSysmoduleLoadModule(VD2_SYSMODULE_VIDEODEC2) < 0) return NULL;

    Ps4HwDec *h = (Ps4HwDec *)calloc(1, sizeof(Ps4HwDec));
    if (!h) return NULL;

    Ps4Vd2ComputeMemory cmem;
    memset(&cmem, 0, sizeof(cmem));
    cmem.size = sizeof(cmem);
    if (sceVideodec2QueryComputeMemoryInfo(&cmem) < 0) {
        ps4_hwdec_close(h);
        return NULL;
    }
    if (cmem.cpuGpuSize > 0) {
        if (dmem_alloc(&h->compute_mem, (size_t)cmem.cpuGpuSize, 0x4000, VD2_MEM_WB_ONION, VD2_PROT_CPU_GPU_RW) < 0) {
            ps4_hwdec_close(h);
            return NULL;
        }
        cmem.cpuGpu = h->compute_mem.addr;
        cmem.cpuGpuSize = h->compute_mem.size;
    }
    Ps4Vd2ComputeConfig ccfg;
    memset(&ccfg, 0, sizeof(ccfg));
    ccfg.size = sizeof(ccfg);
    if (sceVideodec2AllocateComputeQueue(&ccfg, &cmem, &h->queue) < 0 || !h->queue) {
        h->queue = NULL;
        ps4_hwdec_close(h);
        return NULL;
    }

    Ps4Vd2Config cfg;
    memset(&cfg, 0, sizeof(cfg));
    cfg.size = sizeof(cfg);
    cfg.resourceType = VD2_RES_AVC_DEFAULT;
    cfg.codecType = VD2_CODEC_AVC;
    cfg.profile = 100;
    cfg.maxLevel = 42;
    cfg.maxWidth = 1920;
    cfg.maxHeight = 1080;
    cfg.maxDpbFrames = 4;
    cfg.pipelineDepth = high_res ? 2u : 1u;
    cfg.computeQueue = (uint64_t)(uintptr_t)h->queue;
    cfg.cpuAffinity = 0x3f;
    cfg.cpuPriority = 490;
    cfg.optimizeProgressive = 1;

    Ps4Vd2Mem mem;
    memset(&mem, 0, sizeof(mem));
    mem.size = sizeof(mem);
    if (sceVideodec2QueryDecoderMemoryInfo(&cfg, &mem) < 0) {
        ps4_hwdec_close(h);
        return NULL;
    }

    size_t frame_align = mem.frameAlignment > 0x4000 ? (size_t)mem.frameAlignment : 0x4000;
    size_t frame_sz = align_up(mem.maxFrameSize > 0 ? (size_t)mem.maxFrameSize : (size_t)(1920 * 1088 * 3 / 2), frame_align);
    size_t min_frame = (size_t)(1920 * 1080 * 3 / 2);
    if (frame_sz < min_frame) {
        ps4_hwdec_close(h);
        return NULL;
    }

    if (mem.cpuSize > 0) {
        size_t cs = align_up((size_t)mem.cpuSize, 0x4000);
        if (sceKernelMapNamedFlexibleMemory(&h->cpu_mem, cs, VD2_PROT_CPU_RW, 0, "CrownVdecCpu") < 0 || !h->cpu_mem) {
            h->cpu_mem = NULL;
            ps4_hwdec_close(h);
            return NULL;
        }
        h->cpu_size = cs;
        mem.cpu = h->cpu_mem;
        mem.cpuSize = cs;
    }
    if (mem.gpuSize > 0) {
        if (dmem_alloc(&h->gpu_mem, (size_t)mem.gpuSize, 0x4000, VD2_MEM_WC_GARLIC, VD2_PROT_CPU_WRITE_GPU_RW) < 0) {
            ps4_hwdec_close(h);
            return NULL;
        }
        mem.gpu = h->gpu_mem.addr;
        mem.gpuSize = h->gpu_mem.size;
    }
    if (mem.cpuGpuSize > 0) {
        if (dmem_alloc(&h->cpugpu_mem, (size_t)mem.cpuGpuSize, 0x4000, VD2_MEM_WB_ONION, VD2_PROT_CPU_GPU_RW) < 0) {
            ps4_hwdec_close(h);
            return NULL;
        }
        mem.cpuGpu = h->cpugpu_mem.addr;
        mem.cpuGpuSize = h->cpugpu_mem.size;
    }
    if (dmem_alloc(&h->input_mem, VD2_INPUT_CAP, 0x4000, VD2_MEM_WB_ONION, VD2_PROT_CPU_GPU_RW) < 0) {
        ps4_hwdec_close(h);
        return NULL;
    }
    for (int i = 0; i < VD2_FRAME_COUNT; i++) {
        if (dmem_alloc(&h->frames[i], frame_sz, frame_align, VD2_MEM_WB_ONION, VD2_PROT_CPU_GPU_RW) < 0) {
            ps4_hwdec_close(h);
            return NULL;
        }
    }

    if (sceVideodec2CreateDecoder(&cfg, &mem, &h->dec) < 0 || !h->dec) {
        h->dec = NULL;
        ps4_hwdec_close(h);
        return NULL;
    }
    __atomic_store_n(&g_last_gnm_submit, ticks(), __ATOMIC_RELEASE);
    __atomic_store_n(&g_hwdec_gnm_used, 1, __ATOMIC_RELEASE);
    return h;
}

int ps4_hwdec_decode(void *handle, const unsigned char *annexb, int len,
                     uint32_t *dst_rgb, int dst_w, int dst_h,
                     int *out_src_w, int *out_src_h,
                     int rshift, int gshift, int bshift) {
    if (!handle || !annexb || len <= 0 || len > VD2_INPUT_CAP || !dst_rgb || dst_w <= 0 || dst_h <= 0) return -1;
    Ps4HwDec *h = (Ps4HwDec *)handle;

    memcpy(h->input_mem.addr, annexb, (size_t)len);

    Ps4Vd2Input in;
    memset(&in, 0, sizeof(in));
    in.size = sizeof(in);
    in.au = h->input_mem.addr;
    in.auSize = (uint64_t)len;
    in.pts = ++h->pts;
    in.dts = in.pts;

    Ps4Vd2Frame fb;
    memset(&fb, 0, sizeof(fb));
    fb.size = sizeof(fb);
    fb.buffer = h->frames[h->frame_idx].addr;
    fb.bufferSize = h->frames[h->frame_idx].size;

    Ps4Vd2Output out;
    memset(&out, 0, sizeof(out));
    out.size = sizeof(out);

    int32_t rc = sceVideodec2Decode(h->dec, &in, &fb, &out);
    if (fb.accepted) h->frame_idx = (h->frame_idx + 1) % VD2_FRAME_COUNT;
    if (rc < 0) return -2;
    if (out.error) return -2;
    if (!out.valid) return 0;
    if (!out.buffer || !out.width || !out.height || out.width > 1920 || out.height > 1088 ||
        (out.width & 1) || (out.height & 1)) return -3;

    int w = (int)out.width;
    int ht = (int)out.height;
    int pitch = out.pitchBytes ? (int)out.pitchBytes : (out.pitch ? (int)out.pitch : ((w + 63) & ~63));
    if (w > 1920 || ht > 1088 || pitch < w) return -3;

    int aligned_h = (ht + 15) & ~15;
    uint64_t uv_off = (uint64_t)pitch * (uint64_t)ht;
    if ((ht & 15) != 0 && out.bufferSize >= (uint64_t)pitch * (uint64_t)aligned_h * 3 / 2) {
        uv_off = (uint64_t)pitch * (uint64_t)aligned_h;
    }
    uint64_t total_bytes = uv_off + (uint64_t)pitch * (uint64_t)(ht / 2);
    if (total_bytes > out.bufferSize && out.bufferSize > 0) return -3;
    // Only read NV12 data inside a frame allocation owned by this decoder.
    int owned = 0;
    for (int i = 0; i < VD2_FRAME_COUNT; ++i) {
        uintptr_t offset = (uintptr_t)out.buffer - (uintptr_t)h->frames[i].addr;
        if (offset <= h->frames[i].size && total_bytes <= h->frames[i].size - offset) {
            owned = 1;
            break;
        }
    }
    if (!owned) return -3;
    flush_lines(out.buffer, (size_t)total_bytes);

    const uint8_t *y = (const uint8_t *)out.buffer;
    const uint8_t *uv = y + uv_off;

    if (out_src_w) *out_src_w = w;
    if (out_src_h) *out_src_h = ht;
    return nv12_to_rgb32_scaled(y, pitch, uv, pitch, w, ht, dst_rgb, dst_w, dst_h,
                                rshift, gshift, bshift);
}
