"""Ordinary GTK unknown-save reconciliation with a narrowly scoped renameat fault.

Usage: probe-settings-save-unknown.py DESKTOP, with SODA_TEST_RENAME_HOOK set to
an absolute precompiled shared library built by the caller from HOOK_SOURCE.
The driver never compiles it. The hook must be reviewed before use; it targets
only one process, private directory and desktop.json and fires once.
"""
from contextlib import ExitStack
import importlib.util
import json
import os
from pathlib import Path
import tempfile

# Compile separately with: cc -shared -fPIC -pthread -o LIB SOURCE -ldl
HOOK_SOURCE = r'''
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
'''

path = Path(__file__).with_name('probe-settings-save-races.py')
spec = importlib.util.spec_from_file_location('settings_save_races', path)
common = importlib.util.module_from_spec(spec)
spec.loader.exec_module(common)
gui = common.gui
fixture = common.fixture
window = common.window


def main(desktop):
    initial, accepted, draft = (f'http://127.0.0.1:{port}' for port in (4500, 4501, 4502))
    hook = Path(os.environ['SODA_TEST_RENAME_HOOK']).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='settings-save-unknown-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        screen, config, env = common.base(root, stack)
        common.seed(config, initial)
        owner, entered, release = (root / name for name in ('owner', 'entered', 'release'))
        env.update({'LD_PRELOAD': str(hook), 'SODA_HOOK_DIR': str(config.parent.resolve()),
                    'SODA_HOOK_OWNER': str(owner), 'SODA_HOOK_ENTERED': str(entered),
                    'SODA_HOOK_RELEASE': str(release)})
        with window(str(desktop), env, ['settings']) as child:
            owner.write_text(str(child.pid))
            common.expect_ui(screen, child, initial, 192)
            common.entry(screen, child, accepted)
            common.action(screen, child, '保存')
            fixture.until(entered.exists, timeout=8)
            screen.observe(child.pid, '保存中')
            common.entry(screen, child, draft)
            release.touch()
            screen.observe(child.pid, '保存結果を確認できません。再読込みしてください。')
            common.expect_file(config, accepted, 192)
            common.expect_ui(screen, child, draft, 192)
            assert not screen.tree(child.pid)['保存'].get_state_set().contains(screen.atspi.StateType.SENSITIVE)
            common.reload_keep(screen, child)
            fixture.until(lambda: any(
                name and ('別の窓の最新値:' in name or '保存先の最新値:' in name)
                and accepted in name for name in screen.tree(child.pid)))
            common.expect_ui(screen, child, draft, 192)
            common.action(screen, child, '保存')
            screen.observe(child.pid, '保存しました。')
            common.expect_file(config, draft, 192)
            gui.WINDOW = common.TITLE
            screen.close(child)
        print('ok unknown save blocks writes, keeps newer draft and reconciles before retry', flush=True)


if __name__ == '__main__':
    common.isolated_main(main)
