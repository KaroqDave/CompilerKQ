#define HEADER <stdio.h>
#include HEADER

char message[] = "contents";
char *suffix = message + 3;
int count;

int main(void) {
    FILE *stream = stdout;
    if (fputs(message, stream) < 0) return 1;
    count = fprintf(stream, ": %s %d\n", suffix, 42);
    return count == 11 ? 0 : 2;
}
