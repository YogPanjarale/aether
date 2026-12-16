// The `conns` benchmark's server: accepts 100 connections on port 7313 and
// serves them all from one thread with `epoll`, sending back whatever each
// is sent until the client closes it; exits when all 100 have closed.
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <unistd.h>

#define CONNS 100

int main(void) {
    int l = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(7313), .sin_addr.s_addr = htonl(INADDR_ANY)};
    if (bind(l, (struct sockaddr *)&a, sizeof a) || listen(l, 128)) return 1;
    int ep = epoll_create1(0);
    for (int i = 0; i < CONNS; i++) {
        int c = accept(l, 0, 0);
        if (c < 0) return 1;
        fcntl(c, F_SETFL, fcntl(c, F_GETFL) | O_NONBLOCK);
        struct epoll_event e = {.events = EPOLLIN, .data.fd = c};
        epoll_ctl(ep, EPOLL_CTL_ADD, c, &e);
    }
    close(l);
    int open = CONNS;
    char buf[4096];
    struct epoll_event ev[64];
    while (open > 0) {
        int n = epoll_wait(ep, ev, 64, -1);
        for (int i = 0; i < n; i++) {
            int c = ev[i].data.fd;
            ssize_t r = read(c, buf, sizeof buf);
            if (r <= 0) {
                close(c);
                open--;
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
    return 0;
}
