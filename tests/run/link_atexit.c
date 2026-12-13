#include <stdio.h>
#include <stdlib.h>

static void done(void) { puts("done"); }

int main(int argc, char **argv) {
    if (atexit(done)) return 1;
    printf("%d ", argc);
    return argv[argc] != 0;
}
