
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

static _Atomic int fired = 0;
static pthread_once_t resolver_once = PTHREAD_ONCE_INIT;
static int (*real_renameat)(int, const char *, int, const char *);
static void resolve_renameat(void) {
    real_renameat = dlsym(RTLD_NEXT, "renameat");
}
int renameat(int oldfd, const char *oldpath, int newfd, const char *newpath) {
    pthread_once(&resolver_once, resolve_renameat);
    if (!real_renameat) { errno = EIO; return -1; }
    const char *dir = getenv("SODA_HOOK_DIR");
    const char *owner = getenv("SODA_HOOK_OWNER");
    const char *entered = getenv("SODA_HOOK_ENTERED");
    const char *release = getenv("SODA_HOOK_RELEASE");
    char linkpath[64], actual[PATH_MAX], pidbuf[64] = {0};
    if (!dir || !owner || !entered || !release || !newpath || strcmp(newpath, "desktop.json"))
        return real_renameat(oldfd, oldpath, newfd, newpath);
    snprintf(linkpath, sizeof(linkpath), "/proc/self/fd/%d", newfd);
    ssize_t n = readlink(linkpath, actual, sizeof(actual) - 1);
    if (n < 0) return real_renameat(oldfd, oldpath, newfd, newpath);
    actual[n] = 0;
    int fd = open(owner, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return real_renameat(oldfd, oldpath, newfd, newpath);
    ssize_t count = read(fd, pidbuf, sizeof(pidbuf) - 1);
    close(fd);
    if (count <= 0 || strtol(pidbuf, NULL, 10) != (long)getpid() || strcmp(actual, dir))
        return real_renameat(oldfd, oldpath, newfd, newpath);
    int expected = 0;
    if (!atomic_compare_exchange_strong(&fired, &expected, 1))
        return real_renameat(oldfd, oldpath, newfd, newpath);
    fd = open(entered, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    if (fd < 0) { errno = EIO; return -1; }
    close(fd);
    struct timespec pause = { .tv_sec = 0, .tv_nsec = 10000000 };
    struct timespec start, now;
    clock_gettime(CLOCK_MONOTONIC, &start);
    do {
        if (access(release, F_OK) == 0) {
            int result = real_renameat(oldfd, oldpath, newfd, newpath);
            if (result == 0) { errno = EIO; return -1; }
            return result;
        }
        nanosleep(&pause, NULL);
        clock_gettime(CLOCK_MONOTONIC, &now);
    } while (now.tv_sec - start.tv_sec < 10);
    errno = EIO;
    return -1;
}
