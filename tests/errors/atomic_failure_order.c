// expect-error: 2:75: error: failure memory order exceeds success order
int f(int *p, int *q) { return __atomic_compare_exchange_n(p, q, 1, 0, 0, 5); }
