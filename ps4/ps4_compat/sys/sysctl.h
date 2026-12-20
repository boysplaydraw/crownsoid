#ifndef PS4_COMPAT_SYS_SYSCTL_H
#define PS4_COMPAT_SYS_SYSCTL_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
int sceKernelUsleep(unsigned int microseconds);
static inline int usleep(unsigned int microseconds) {
    return sceKernelUsleep(microseconds);
}
static inline int sysctlbyname(const char *name, void *oldp, size_t *oldlenp,
                               const void *newp, size_t newlen) {
    (void)name; (void)newp; (void)newlen;
    if (oldp && oldlenp && *oldlenp >= sizeof(int)) {
        *(int *)oldp = 6; /* PS4 exposes 6 CPU cores to apps. */
        *oldlenp = sizeof(int);
        return 0;
    }
    return -1;
}
#ifdef __cplusplus
}
#endif
#endif
