// Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
// to disk after every 100 (group commit), then prints the record count and
// the file's size. The file is removed first, so every run starts empty.
#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>

#define RECORDS 20000
#define BATCH 100

int main(void) {
    unlink("appendlog.dat");
    int fd = open("appendlog.dat", O_WRONLY | O_CREAT | O_APPEND, 0644);
    if (fd < 0) return 1;
    unsigned char record[64] = {0};
    unsigned i = 0;
    while (i < RECORDS) {
        record[0] = i & 255;
        record[1] = (i >> 8) & 255;
        if (write(fd, record, sizeof record) != sizeof record) return 1;
        i++;
        if (i % BATCH == 0 && fsync(fd) != 0) return 1;
    }
    struct stat st;
    fstat(fd, &st);
    close(fd);
    printf("%u %lld\n", i, (long long)st.st_size);
    return 0;
}
