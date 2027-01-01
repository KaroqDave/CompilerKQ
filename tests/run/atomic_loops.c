#include <pthread.h>

// Operations built on compare-exchange loops must not lose an update.
enum { THREADS = 4, STEPS = 20000 };
static int lock, guarded;
static unsigned char bits[3];
static unsigned long toggled;
static unsigned short total;
static _Atomic unsigned long shared;
static _Atomic unsigned char mask;

static void *worker(void *arg) {
    int me = *(int *)arg;
    for (int i = 0; i < STEPS; i++) {
        __atomic_fetch_or(&bits[1], 1 << me, __ATOMIC_RELAXED);
        if (!(__atomic_fetch_and(&bits[1], ~(1 << me), __ATOMIC_RELAXED) >> me & 1)) return arg;
        __atomic_xor_fetch(&toggled, 1ul << (me * 16 + i % 16), __ATOMIC_RELAXED);
        __sync_fetch_and_add(&total, 1);
        shared += i % 2 ? 3 : -1;
        shared++;
        mask ^= 1 << me;
        while (!__sync_bool_compare_and_swap(&lock, 0, 1)) {}
        guarded++;
        __sync_lock_release(&lock);
        while (__atomic_exchange_n(&lock, 1, __ATOMIC_ACQUIRE)) {}
        guarded++;
        __atomic_store_n(&lock, 0, __ATOMIC_RELEASE);
    }
    return 0;
}

int main(void) {
    pthread_t threads[THREADS];
    int ids[THREADS];
    for (int i = 0; i < THREADS; i++) {
        ids[i] = i;
        if (pthread_create(&threads[i], 0, worker, &ids[i])) return 1;
    }
    for (int i = 0; i < THREADS; i++) {
        void *failed;
        if (pthread_join(threads[i], &failed) || failed) return 2;
    }
    if (bits[0] || bits[1] || bits[2] || toggled) return 3;
    if (total != (unsigned short)(THREADS * STEPS)) return 4;
    if (mask || shared != 2 * THREADS * STEPS) return 5;
    return guarded != 2 * THREADS * STEPS;
}
