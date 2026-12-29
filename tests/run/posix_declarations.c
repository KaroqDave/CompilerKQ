#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <unistd.h>
int main(void) {
    char c;
    int fd = fileno(stdout);
    if (fd < 0 || write(fd, "ok\n", 3) != 3) return 1;
    return read(-1, &c, 1) == -1 ? 42 : 2;
}
