struct item { unsigned long id; char payload[5]; };
static int calls;
static int count(int n) { calls++; return n; }

static int sum(int n, struct item *items[n], int a, int b, int c, int d, int e) {
    int total = a + b + c + d + e;
    for (int i = 0; i < n; ++i) total += items[i]->id;
    return total;
}

int main(void) {
    int n = 5;
    struct item data[count(n)], *ptrs[n++];
    if (calls != 1 || n != 6 || (unsigned long)data % 16) return 1;
    if (sizeof data != 5 * sizeof(struct item) || sizeof ptrs != 5 * sizeof(void *)) return 2;
    for (int i = 0; i < 5; ++i) {
        ptrs[i] = &data[i];
        data[i].id = i + 1;
    }
    if (sum(5, ptrs, 2, 4, 6, 7, 8) != 42) return 3;
    if (sizeof(int[count(n)]) != 24 || calls != 2) return 4;
    if (_Alignof(long[count(n)]) != 8 || calls != 2) return 5;
    if (sizeof data[n++] != sizeof(struct item) || n != 6) return 6;
    return 0;
}
