#include <alloca.h>
static int sum(int a, int b, int c, int d, int e, int f, int g, int h) {
    return a + b + c + d + e + f + g + h;
}
static int store(int *p, int value) {
    *p = value;
    return *p + ((unsigned long)p & 15);
}
int main(void) {
    int n = 23;
    int *p;
    {
        int a[n];
        a[n - 1] = 9;
        p = alloca(n++);
        *p = a[n - 2];
    }
    for (int i = 0; i < 10; ++i) {
        char b[n * 3];
        for (int j = 0; j < n * 3; j++) b[j] = 1;
    }
    int x = sum(1, store(__builtin_alloca(7), 2), 3, 4, 5, 6, 7, 5);
    return n == 24 ? *p + x : 1;
}
