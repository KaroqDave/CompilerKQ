#include <pthread.h>

enum { THREADS = 4, STEPS = 20000, TOTAL = THREADS * STEPS };
static int ready, start, step;
static unsigned tickets;
static unsigned long remaining = TOTAL;
static long long balance;

struct sums {
    unsigned long old, updated;
};

static void *worker(void *data) {
    struct sums *s = data;
    __atomic_add_fetch(&ready, 1, __ATOMIC_SEQ_CST);
    while (!__atomic_load_n(&start, __ATOMIC_SEQ_CST)) {}
    for (int i = 0; i < STEPS; i++) {
        s->old += __atomic_fetch_add(&tickets, 1, __ATOMIC_RELAXED);
        s->updated += __atomic_sub_fetch(&remaining, 1, __ATOMIC_RELAXED);
        __atomic_add_fetch(&balance, step, __ATOMIC_RELAXED);
    }
    return 0;
}

int main(void) {
    pthread_t threads[THREADS];
    struct sums sums[THREADS] = {0};
    for (int i = 0; i < THREADS; i++)
        if (pthread_create(&threads[i], 0, worker, &sums[i])) return 1;
    while (__atomic_load_n(&ready, __ATOMIC_SEQ_CST) != THREADS) {}
    // Publish a non-atomic value to all workers.
    step = -3;
    __atomic_store_n(&start, 1, __ATOMIC_SEQ_CST);
    unsigned long old = 0, updated = 0;
    for (int i = 0; i < THREADS; i++) {
        if (pthread_join(threads[i], 0)) return 2;
        old += sums[i].old;
        updated += sums[i].updated;
    }
    if (tickets != TOTAL || remaining || balance != -3 * TOTAL) return 3;
    // Each sequence must yield every value from zero to TOTAL - 1.
    unsigned long expected = (unsigned long)TOTAL * (TOTAL - 1) / 2;
    return old != expected || updated != expected;
}
