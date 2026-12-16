# Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
# to disk after every 100 (group commit), then prints the record count and
# the file's size. The file is removed first, so every run starts empty.
import os

RECORDS = 20000
BATCH = 100

try:
    os.remove("appendlog.dat")
except FileNotFoundError:
    pass
fd = os.open("appendlog.dat", os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)
record = bytearray(64)
i = 0
while i < RECORDS:
    record[0] = i & 255
    record[1] = (i >> 8) & 255
    os.write(fd, record)
    i += 1
    if i % BATCH == 0:
        os.fsync(fd)
size = os.fstat(fd).st_size
os.close(fd)
print(i, size)
