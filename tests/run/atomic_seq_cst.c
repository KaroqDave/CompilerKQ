#include <pthread.h>

// In a single total order of the four operations, the first store must
// be visible to the other thread's load. Both loads cannot read zero.
enum { ROUNDS = 16384, BATCH = 256 };
static long sent[2][ROUNDS], seen[2][ROUNDS];
static int ready;

static void *exchange(void *arg) {
    int me = *(int *)arg;
    for (int i = 0; i < ROUNDS; i++) {
        if (i % BATCH == 0) {
            __atomic_add_fetch(&ready, 1, __ATOMIC_SEQ_CST);
            while (__atomic_load_n(&ready, __ATOMIC_SEQ_CST) < 2 * (i / BATCH + 1)) {}
        }
        __atomic_store_n(&sent[me][i], 1, __ATOMIC_SEQ_CST);
        seen[me][i] = __atomic_load_n(&sent[1 - me][i], __ATOMIC_SEQ_CST);
    }
    return 0;
}

int main(void) {
    int a = 0, b = 1;
    pthread_t thread;
    if (pthread_create(&thread, 0, exchange, &a)) return 1;
    exchange(&b);
    if (pthread_join(thread, 0)) return 2;
    for (int i = 0; i < ROUNDS; i++)
        if (!seen[0][i] && !seen[1][i]) return 3;
    return 0;
}
