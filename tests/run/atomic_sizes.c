#include <stdbool.h>
#include <stdio.h>

// Every operation on every integer size, next to untouched neighbours.
#define SIZES(M) \
    M(signed char) M(unsigned char) M(short) M(unsigned short) \
    M(int) M(unsigned) M(long) M(unsigned long long)

#define OPERATIONS(T) { \
    T v[3] = {-1, 100, -1}; \
    T *p = &v[1]; \
    show(__atomic_fetch_add(p, 100, __ATOMIC_ACQUIRE)); \
    show(__atomic_add_fetch(p, 100, __ATOMIC_RELEASE)); \
    show(__atomic_fetch_sub(p, 7, __ATOMIC_ACQ_REL)); \
    show(__atomic_sub_fetch(p, 300, __ATOMIC_CONSUME)); \
    show(__atomic_fetch_or(p, 0x5a5a, __ATOMIC_RELAXED)); \
    show(__atomic_or_fetch(p, 0x81, __ATOMIC_SEQ_CST)); \
    show(__atomic_fetch_and(p, ~0x10, __ATOMIC_RELAXED)); \
    show(__atomic_and_fetch(p, 0x7ff3, __ATOMIC_RELAXED)); \
    show(__atomic_fetch_xor(p, -1, __ATOMIC_RELAXED)); \
    show(__atomic_xor_fetch(p, 0x180, __ATOMIC_RELAXED)); \
    show(__atomic_fetch_nand(p, 0x3c, __ATOMIC_RELAXED)); \
    show(__atomic_nand_fetch(p, 0xff, __ATOMIC_RELAXED)); \
    show(__atomic_exchange_n(p, 1234567890123, __ATOMIC_RELEASE)); \
    show(__atomic_load_n(p, __ATOMIC_ACQUIRE)); \
    __atomic_store_n(p, 77, __ATOMIC_RELEASE); \
    show(__sync_fetch_and_add(p, 60)); \
    show(__sync_add_and_fetch(p, 60)); \
    show(__sync_fetch_and_sub(p, 1)); \
    show(__sync_sub_and_fetch(p, 2)); \
    show(__sync_fetch_and_or(p, 9)); \
    show(__sync_or_and_fetch(p, 6)); \
    show(__sync_fetch_and_and(p, 0xfe)); \
    show(__sync_and_and_fetch(p, 0xfd)); \
    show(__sync_fetch_and_xor(p, 0xff)); \
    show(__sync_xor_and_fetch(p, 3)); \
    show(__sync_fetch_and_nand(p, 5)); \
    show(__sync_nand_and_fetch(p, 6)); \
    show(__sync_val_compare_and_swap(p, 1, 2)); \
    show(__sync_val_compare_and_swap(p, *p, -3)); \
    show(__sync_bool_compare_and_swap(p, -3, -5)); \
    show(__sync_bool_compare_and_swap(p, -3, -6)); \
    show(__sync_lock_test_and_set(p, 1)); \
    __sync_lock_release(p); \
    show(*p); \
    T old = 5, new = -9; \
    show(__atomic_compare_exchange_n(p, &old, new, 1, __ATOMIC_RELEASE, __ATOMIC_RELAXED)); \
    show(old); \
    show(__atomic_compare_exchange(p, &old, &new, 0, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE)); \
    show(*p); \
    new = 42; \
    __atomic_store(p, &new, __ATOMIC_SEQ_CST); \
    new = 43; \
    __atomic_exchange(p, &new, &old, __ATOMIC_SEQ_CST); \
    show(old); \
    __atomic_load(p, &old, __ATOMIC_SEQ_CST); \
    show(old); \
    _Static_assert(_Generic(__atomic_fetch_or(p, 1, 0), T: 1, default: 0), "type"); \
    _Static_assert(_Generic(__sync_val_compare_and_swap(p, 1, 1), T: 1, default: 0), "type"); \
    show(v[0] == (T)-1 && v[2] == (T)-1); \
    puts(#T); \
}

static void show(long long n) {
    printf("%lld ", n);
}

static int calls;

static int *counted(int *p) {
    calls++;
    return p;
}

int main(void) {
    SIZES(OPERATIONS)

    int a[2] = {1, 2}, *p = a, *q = a;
    int *old = __atomic_exchange_n(&p, a + 1, __ATOMIC_SEQ_CST);
    printf("%d %d\n", *old, *__atomic_load_n(&p, __ATOMIC_ACQUIRE));
    printf("%d ", __atomic_compare_exchange_n(&p, &q, 0, 0, 5, 5));
    printf("%d ", __atomic_compare_exchange_n(&p, &q, 0, 0, 5, 5));
    printf("%d %d\n", p == 0, q == a + 1);
    __atomic_store_n(&p, (void *)a, __ATOMIC_RELEASE);
    printf("%d %d\n", __sync_bool_compare_and_swap(&p, a, a + 1), *p);

    double d = 1.5, e = 2.5, f;
    float g = -0.25f, h;
    __atomic_exchange(&d, &e, &f, __ATOMIC_SEQ_CST);
    __atomic_load(&g, &h, __ATOMIC_RELAXED);
    printf("%g %g %g\n", d, f, h);

    bool flag = false;
    char lock = 0;
    printf("%d ", __atomic_test_and_set(&flag, __ATOMIC_ACQUIRE));
    printf("%d ", __atomic_test_and_set(&flag, __ATOMIC_SEQ_CST));
    printf("%d ", __atomic_exchange_n(&flag, 0, __ATOMIC_SEQ_CST));
    printf("%d ", __atomic_test_and_set(&lock, __ATOMIC_ACQUIRE) + lock);
    __atomic_clear(&lock, __ATOMIC_RELEASE);
    __atomic_store_n(&flag, 256, __ATOMIC_RELAXED);
    printf("%d %d\n", lock, flag);

    __atomic_thread_fence(__ATOMIC_SEQ_CST);
    __atomic_thread_fence(__ATOMIC_ACQUIRE);
    __atomic_signal_fence(__ATOMIC_SEQ_CST);
    __sync_synchronize();
    _Static_assert(__atomic_always_lock_free(sizeof(long), 0), "lock-free");
    _Static_assert(!__atomic_always_lock_free(64, 0), "too large");

    // An order can depend on the program, and its effects still happen.
    int order = __ATOMIC_RELEASE, orders = 0;
    __atomic_store_n(a + 1, 2, (orders++, order));
    printf("%d ", __atomic_add_fetch(a, 0, order - orders));
    __atomic_thread_fence(orders++ ? order : __ATOMIC_ACQUIRE);
    printf("%d %d\n", __atomic_load_n(a + 1, order - 3), orders);

    // Each operand is evaluated once, also in a retry loop.
    int n = __atomic_or_fetch(counted(a), *counted(a + 1), __ATOMIC_SEQ_CST);
    n += __sync_val_compare_and_swap(counted(a), 3, *counted(a + 1));
    n += __atomic_is_lock_free(4, counted(a));
    printf("%d %d %d\n", n, a[0], calls);

    enum { LOW = 1, HIGH = 6 } mode = LOW;
    __atomic_fetch_or(&mode, HIGH, __ATOMIC_RELAXED);
    return mode;
}
