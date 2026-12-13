#include <signal.h>
#include <stdlib.h>

int order(const void *p, const void *q) {
    return *(const int *)p - *(const int *)q;
}

int main(void) {
    int a[] = {7, 42, 3};
    qsort(a, 3, sizeof(int), order);
    if (signal(SIGINT, SIG_IGN) == SIG_ERR) return 1;
    return a[2];
}
