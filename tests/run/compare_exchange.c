#include <stdio.h>
#include <pthread.h>
static long total;
static void *add(void *arg) {
    for (int i = 0; i < 10000; i++) {
        long old = __atomic_load_n(&total, 0);
        while (!__atomic_compare_exchange_n(&total, &old, old + 1, 0, 5, 5)) {}
    }
    return arg;
}
int main(void) {
    pthread_t thread;
    if (pthread_create(&thread, 0, add, 0)) return 1;
    add(0);
    pthread_join(thread, 0);
    int target = 41, expected = 0;
    if (__atomic_compare_exchange_n(&target, &expected, 1, 0, 0, 0)) return 2;
    if (expected != 41) return 3;
    if (!__atomic_compare_exchange_n(&target, &expected, 42, 0, 5, 0)) return 4;
    printf("%ld %d %d %d\n", total, expected, target, __builtin_clzll((unsigned long long)total));
}
