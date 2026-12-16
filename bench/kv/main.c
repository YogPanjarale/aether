// The `kv` benchmark's server: a key-value store on port 7312 for one
// connection, with fixed-size binary requests (see `client.rs`). C has no
// standard map, so this is a plain open-addressing table, probed linearly
// and grown at half full. Keys are never 0, so 0 marks an empty slot.
#include <netinet/in.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef struct { uint64_t key, value; } Slot;
static Slot *slots;
static size_t cap = 16, len = 0;

static size_t home(uint64_t k) {
    k ^= k >> 30; k *= 0xbf58476d1ce4e5b9ULL;
    k ^= k >> 27; k *= 0x94d049bb133111ebULL;
    return (k ^ (k >> 31)) & (cap - 1);
}

static Slot *find(uint64_t key) {
    size_t i = home(key);
    while (slots[i].key && slots[i].key != key) i = (i + 1) & (cap - 1);
    return &slots[i];
}

static void grow(void) {
    Slot *old = slots;
    size_t old_cap = cap;
    cap *= 2;
    slots = calloc(cap, sizeof(Slot));
    for (size_t i = 0; i < old_cap; i++)
        if (old[i].key) *find(old[i].key) = old[i];
    free(old);
}

static uint64_t get64(const unsigned char *p) { uint64_t v; memcpy(&v, p, 8); return v; }

int main(void) {
    slots = calloc(cap, sizeof(Slot));
    int l = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(7312), .sin_addr.s_addr = htonl(INADDR_ANY)};
    if (bind(l, (struct sockaddr *)&a, sizeof a) || listen(l, 128)) return 1;
    int c = accept(l, 0, 0);
    if (c < 0) return 1;
    unsigned char pending[4096 + 16], out[2056];
    size_t have = 0;
    for (;;) {
        ssize_t n = read(c, pending + have, 4096);
        if (n <= 0) break;
        have += n;
        size_t at = 0, o = 0;
        for (; at + 16 <= have; at += 16) {
            uint64_t key = get64(pending + at), value = get64(pending + at + 8), reply = 0;
            Slot *s = find(key);
            if (value == 0) {
                if (s->key) reply = s->value;
            } else if (s->key) {
                reply = s->value;
                s->value = value;
            } else {
                if ((len + 1) * 2 > cap) { grow(); s = find(key); }
                s->key = key; s->value = value; len++;
            }
            memcpy(out + o, &reply, 8);
            o += 8;
        }
        memmove(pending, pending + at, have - at);
        have -= at;
        for (size_t off = 0; off < o;) {
            ssize_t w = write(c, out + off, o - off);
            if (w <= 0) return 0;
            off += w;
        }
    }
    close(c);
    close(l);
    return 0;
}
