// Zecmail Android change, 2026-12-28. GPL-3.0-or-later.
// Refuse standalone use. If the wallet dies, stop even with the pipe blocked.
// PR_SET_PDEATHSIG is thread-specific on Linux. The wallet spawns from a
// blocking executor, so monitor the parent process instead of a worker thread.
#pragma once
#include <cstdlib>
#include <cstring>
#include <climits>
#include <cerrno>
#include <pthread.h>
#include <unistd.h>
#include <time.h>

namespace zecmail_android {
static pid_t owner = 0;
static void *watch_owner(void *) {
    for (;;) {
        if (getppid() != owner) _exit(72);
        timespec delay = {1, 0};
        while (nanosleep(&delay, &delay) < 0) {
            if (errno != EINTR) _exit(72);
        }
    }
}
static bool allow(int argc, char **argv) {
    if (argc != 3 || strcmp(argv[1], "-c") != 0 ||
        strcmp(argv[2], "miner.json") != 0) return false;
    const char *pid = getenv("ZECMAIL_MINER_PARENT");
    if (!pid || !*pid || *pid == '0' || strspn(pid, "0123456789") != strlen(pid)) return false;
    errno = 0;
    const long value = strtol(pid, nullptr, 10);
    if (errno || value < 2 || value > INT_MAX || getppid() != value) return false;
    owner = static_cast<pid_t>(value);
    pthread_t thread;
    return pthread_create(&thread, nullptr, watch_owner, nullptr) == 0 &&
           pthread_detach(thread) == 0 && getppid() == owner;
}
}
