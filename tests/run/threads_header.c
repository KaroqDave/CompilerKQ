#ifndef __STDC_NO_THREADS__
#include <threads.h>
#endif
#include <stdio.h>

static thread_local int mine = 1;
static mtx_t lock;
static int total;

static int work(void *arg) {
    mine += *(int *)arg;
    mtx_lock(&lock);
    total += mine;
    mtx_unlock(&lock);
    return mine;
}

int main(void) {
    thrd_t threads[3];
    int ids[3] = {1, 2, 3}, result, sum = 0;
    if (mtx_init(&lock, mtx_plain) != thrd_success) return 1;
    for (int i = 0; i < 3; i++)
        if (thrd_create(&threads[i], work, &ids[i]) != thrd_success) return 1;
    for (int i = 0; i < 3; i++) {
        thrd_join(threads[i], &result);
        sum += result;
    }
    printf("%d %d %d\n", total, sum, mine);
    return 0;
}
