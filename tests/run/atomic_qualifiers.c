// expect-exit: 0
// Qualifiers on and around _Atomic, in declarations and in builtins.
typedef const int Fixed;
struct Node { _Atomic const int key; const _Atomic(long) wide; int *_Atomic const link; };
static int target = 9;
static _Atomic Fixed typed = 3;
static const _Atomic int list[2] = { 1, 2 };
static _Atomic volatile unsigned char narrow = 255;

static long sum(const struct Node *node, int *const _Atomic *slot) {
    return node->key + node->wide + *node->link + **slot;
}

int main(void) {
    struct Node node = { 4, 5, &target };
    int *const _Atomic held = &target;
    int *_Atomic restrict moved = &target;
    const int *const _Atomic *none = 0;
    if (sum(&node, &held) != 27 || typed + list[1] != 5 || none) return 1;
    if (moved++ != &target || moved-- != &target + 1) return 2;
    if (++narrow != 0 || (narrow -= 3) != 253) return 3;
    const int old = 5;
    volatile int place = 0;
    int got;
    __atomic_store(&place, &old, 5);
    __atomic_load(&place, &got, 5);
    if (got != 5 || __atomic_load_n(&typed, 0) != 3) return 4;
    volatile long total;
    if (__builtin_add_overflow(list[0], old, &total) || total != 6) return 5;
    const __auto_type copied = list[1];
    __auto_type text = "abc";
    if (copied != 2 || text[1] != 'b') return 6;
    if (_Generic(&list[0], const _Atomic int *: 0, default: 1)) return 7;
    if (_Generic(list[0], int: 0, default: 1)) return 8;
    if (!__builtin_types_compatible_p(const _Atomic int, int)) return 9;
    if (__builtin_types_compatible_p(const char *, char *)) return 10;
    return 0;
}
