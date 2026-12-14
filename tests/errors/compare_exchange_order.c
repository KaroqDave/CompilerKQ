// expect-error: 3:57: error: failure memory order exceeds success order
int f(int *p, int *old) {
    return __atomic_compare_exchange_n(p, old, 3, 0, 0, 5);
}
