// The GNU builtin path in Redis's atomicvar.h.
#if !defined(__ATOMIC_RELAXED) || __ATOMIC_RELAXED != 0 || __ATOMIC_SEQ_CST != 5
#error missing memory orders
#endif

static unsigned long long counter;
static int addresses, values;

static unsigned long long *address(void) {
    addresses++;
    return &counter;
}

static int delta(void) {
    values++;
    return -2;
}

int main(void) {
    unsigned int u[2] = {0, 17};
    _Static_assert(_Generic(__atomic_fetch_add(u, 1, 0), unsigned int: 1, default: 0), "unsigned");
    _Static_assert(_Generic(__atomic_load_n(&counter, 0), unsigned long long: 1, default: 0), "rank");
    __atomic_store_n(u, -1, __ATOMIC_RELAXED);
    if (__atomic_add_fetch(u, 1, __ATOMIC_RELAXED) != 0 || u[1] != 17) return 1;
    if (__atomic_fetch_add(u, 3, __ATOMIC_SEQ_CST) != 0) return 2;
    if (__atomic_sub_fetch(u, 4, __ATOMIC_RELAXED) != ~0u || u[1] != 17) return 3;

    __atomic_store_n(address(), 1ULL << 48, __ATOMIC_SEQ_CST);
    if (__atomic_fetch_add(address(), delta(), __ATOMIC_RELAXED) != 1ULL << 48) return 4;
    if (__atomic_load_n(address(), __ATOMIC_SEQ_CST) != (1ULL << 48) - 2) return 5;
    if (__atomic_sub_fetch(address(), delta(), __ATOMIC_RELAXED) != 1ULL << 48) return 6;
    if (addresses != 4 || values != 2) return 7;

    volatile int i = -10;
    long long n = __atomic_add_fetch(&i, 1, __ATOMIC_SEQ_CST);
    if (n != -9 || __atomic_load_n(&i, __ATOMIC_RELAXED) != -9) return 8;
    __atomic_store_n(&n, -1, __ATOMIC_RELAXED);
    return __atomic_fetch_add(&n, 2, __ATOMIC_RELAXED) != -1 || n != 1;
}
