//! A directly executed native stand-in. It never connects to an external service.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Build a fixture named for the engine in the isolated test parent.
/// Its working directory contains `started`, `input`, and the `screen` control.
pub(super) fn install(parent: &Path, engine: &str) -> PathBuf {
    assert!(matches!(engine, "claude" | "codex"));
    fs::create_dir_all(parent).expect("create fixture parent");
    let source = parent.join(format!("{engine}-fixture.c"));
    let binary = parent.join(engine);
    fs::write(&source, SOURCE).expect("write fixture source");
    let output = Command::new("/usr/bin/cc")
        .arg("-std=c11")
        .arg("-O2")
        .arg("-Wall")
        .arg("-Wextra")
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("run C compiler");
    assert!(
        output.status.success(),
        "fixture compile failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    binary
}

const SOURCE: &str = r#"
#define _DEFAULT_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/select.h>
#include <termios.h>
#include <unistd.h>

static volatile sig_atomic_t stopping = 0;
static void stop(int sig) { (void)sig; stopping = 1; }

static int write_all(int fd, const void *data, size_t length) {
    const char *p = data;
    while (length) {
        ssize_t n = write(fd, p, length);
        if (n < 0 && errno == EINTR && !stopping) continue;
        if (n <= 0) return -1;
        p += n;
        length -= (size_t)n;
    }
    return 0;
}

static int show(const char *screen, int claude) {
    static const char codex[] = "\033[2J\033[22;1H› \033[23;1H  ? for shortcuts\033[22;3H";
    static const char claude_idle[] = "\033[2J\033[21;1H────────────────\033[22;1H❯ "
        "\033[23;1H────────────────\033[24;1H? for shortcuts\033[22;3H";
    static const char approval[] = "\033[2J\033[20;1HWould you like to run the following command?"
        "\033[21;1H› 1. Yes, proceed (y)"
        "\033[22;1H  2. No, and tell Codex what to do differently (esc)"
        "\033[23;1HPress enter to confirm or esc to cancel\033[21;3H";
    static const char busy[] = "\033[21;1H  ◦ Working (2s • esc to interrupt)\033[22;3H";
    const char *idle = claude ? claude_idle : codex;
    const char *value = strcmp(screen, "approval") == 0 ? approval : idle;
    if (write_all(STDOUT_FILENO, value, strlen(value)) < 0) return -1;
    if (strcmp(screen, "busy") == 0 && write_all(STDOUT_FILENO, busy, strlen(busy)) < 0) return -1;
    return 0;
}

int main(int argc, char **argv) {
    (void)argc;
    const char *name = strrchr(argv[0], '/');
    name = name ? name + 1 : argv[0];
    int claude = strcmp(name, "claude") == 0;
    if (!claude && strcmp(name, "codex") != 0) return 2;
    if (!isatty(STDIN_FILENO)) return 3;
    struct termios term;
    if (tcgetattr(STDIN_FILENO, &term) < 0) return 4;
    cfmakeraw(&term);
    if (tcsetattr(STDIN_FILENO, TCSANOW, &term) < 0) return 5;
    struct sigaction action = {0};
    action.sa_handler = stop;
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGTERM, &action, NULL) < 0) return 6;

    int input = open("input", O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    int started = open("started", O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (input < 0 || started < 0) return 7;
    char pid[32];
    int length = snprintf(pid, sizeof pid, "%ld\n", (long)getpid());
    if (length < 0 || (size_t)length >= sizeof pid || write_all(started, pid, (size_t)length) < 0) return 8;
    close(started);
    if (write_all(STDOUT_FILENO, "\033[?2004h", 8) < 0 || show("idle", claude) < 0) return 9;

    char current[16] = "idle";
    while (!stopping) {
        char next[16] = {0};
        int control = open("screen", O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
        if (control >= 0) {
            ssize_t n = read(control, next, sizeof next - 1);
            close(control);
            if (n > 0) {
                while (n > 0 && (next[n-1] == '\n' || next[n-1] == '\r')) next[--n] = 0;
                if ((strcmp(next, "idle") == 0 || strcmp(next, "busy") == 0 || strcmp(next, "approval") == 0)
                    && strcmp(next, current) != 0) {
                    if (show(next, claude) < 0) break;
                    strcpy(current, next);
                }
            }
        }
        fd_set readable;
        FD_ZERO(&readable);
        FD_SET(STDIN_FILENO, &readable);
        struct timeval timeout = {0, 10000};
        int ready = select(STDIN_FILENO + 1, &readable, NULL, NULL, &timeout);
        if (ready < 0) { if (errno == EINTR) continue; break; }
        if (ready > 0) {
            char bytes[4096];
            ssize_t n = read(STDIN_FILENO, bytes, sizeof bytes);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0 || write_all(input, bytes, (size_t)n) < 0) break;
        }
    }
    close(input);
    return 0;
}
"#;
