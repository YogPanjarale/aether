// The `conns` benchmark's server: a thread per core, each with its own
// socket on port 7313 (`SO_REUSEPORT`) and its own `epoll`, sending back
// whatever each connection is sent until the client closes it. It runs
// until it's stopped; `run.py` stops it with SIGINT once the client is
// done.
#include <fcntl.h>
#include <netinet/in.h>
#include <pthread.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <unistd.h>

static void *serve(void *arg) {
    (void)arg;
    int l = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    int one = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    setsockopt(l, SOL_SOCKET, SO_REUSEPORT, &one, sizeof one);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(7313), .sin_addr.s_addr = htonl(INADDR_ANY)};
    if (bind(l, (struct sockaddr *)&a, sizeof a) || listen(l, 128)) return 0;
    int ep = epoll_create1(0);
    struct epoll_event le = {.events = EPOLLIN, .data.fd = l};
    epoll_ctl(ep, EPOLL_CTL_ADD, l, &le);
    char buf[4096];
    struct epoll_event ev[64];
    for (;;) {
        int n = epoll_wait(ep, ev, 64, -1);
        for (int i = 0; i < n; i++) {
            int c = ev[i].data.fd;
            if (c == l) {
                int s;
                while ((s = accept4(l, 0, 0, SOCK_NONBLOCK)) >= 0) {
                    struct epoll_event e = {.events = EPOLLIN, .data.fd = s};
                    epoll_ctl(ep, EPOLL_CTL_ADD, s, &e);
                }
                continue;
            }
            ssize_t r = read(c, buf, sizeof buf);
            if (r <= 0) {
                close(c);
                continue;
            }
            // Replies are 64 bytes, so the socket's buffer has room; a
            // short write would only wait for it.
            for (ssize_t off = 0; off < r;) {
                ssize_t w = write(c, buf + off, r - off);
                if (w > 0) off += w;
            }
        }
    }
}

int main(void) {
    long cores = sysconf(_SC_NPROCESSORS_ONLN);
    pthread_t t;
    for (long i = 1; i < cores; i++) pthread_create(&t, 0, serve, 0);
    serve(0);
    return 0;
}
