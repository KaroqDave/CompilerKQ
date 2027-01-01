#include <stdatomic.h>
#include <stdio.h>

static atomic_int counter = ATOMIC_VAR_INIT(3);
static _Atomic(unsigned char) small[3] = {1, 254, 3};
static atomic_flag flag = ATOMIC_FLAG_INIT;
struct state {
    char tag;
    _Atomic unsigned long long bits;
    int *_Atomic cursor;
    atomic_uint_least16_t half;
    _Atomic(double) ratio;
};
struct pair { short a, b; };
static _Atomic struct pair pair = {1, 2};
_Static_assert(_Alignof(_Atomic struct pair) == 4 && sizeof(pair) == 4, "raised alignment");
_Static_assert(sizeof(struct state) == 40, "layout");
_Static_assert(ATOMIC_INT_LOCK_FREE == 2 && ATOMIC_POINTER_LOCK_FREE == 2, "lock-free");

static void show(long n) {
    printf("%ld ", n);
}

static int twice(atomic_int value) {
    return value * 2;
}

static atomic_int *places;
static int visits;

static atomic_int *visit(void) {
    visits++;
    return places;
}

int main(void) {
    int data[5] = {10, 20, 30, 40, 50};
    struct state s = {'x', 7, data, 9, 0.5};
    struct state *p = &s;

    // Operators on atomic objects.
    show(counter++);
    show(++counter);
    show(counter--);
    show(--counter);
    show(counter += 4);
    show(counter -= 1);
    show(counter = 12);
    show(counter |= 3);
    show(counter &= ~4);
    show(counter ^= 1);
    puts("");
    show(small[1] += 3);
    show(small[0]--);
    show(small[0]--);
    show(small[0]);
    show(small[1]);
    show(small[2]);
    show(small[2] = 300);
    puts("");
    p->cursor += 3;
    show(*p->cursor);
    show(*p->cursor--);
    show(*--p->cursor);
    show(p->cursor[2]);
    show((int)(p->cursor - data));
    puts("");
    p->bits = (p->bits << 40) + counter;
    p->ratio = p->ratio + 1;
    p->half -= 10;
    printf("%llu %g %d %d\n", p->bits, p->ratio, p->half, p->half > counter);
    printf("%d %d %d\n", -counter, !counter, ~counter + (counter ? counter : 1));

    // Conversions drop _Atomic from a value but not from a pointer.
    _Static_assert(_Generic(counter, int: 1, default: 0), "load");
    _Static_assert(_Generic(&counter, _Atomic int *: 1, default: 0), "address");
    _Static_assert(_Generic((typeof((void)0, counter) *)0, int *: 1, default: 0), "typeof");
    int plain = counter, sum = plain + counter * 2u;
    sum += counter;
    atomic_int other = counter, *q = &other;
    *q = counter;
    switch (other) { case 4: sum = -1; break; default: sum += twice(other) + data[other % 5]; }
    printf("%d %d %d\n", plain, sum, *q && other);
    places = q;
    show(*visit() += 5);
    show((*visit())++);
    show(*visit());
    printf("%d\n", visits);
    _Atomic _Bool done = 0;
    _Bool before = done;
    done = 5;
    printf("%d %d\n", before, done);
    for (atomic_int i = 0; i < 3; i++) printf("%d ", i);
    puts(data[1] == 20 ? "ok" : "bad");

    // The generic functions of <stdatomic.h>.
    atomic_store(&counter, 40);
    atomic_init(&other, 5);
    int expected = 41;
    show(atomic_compare_exchange_strong(&counter, &expected, 1));
    printf("%d ", expected);
    while (!atomic_compare_exchange_weak_explicit(&counter, &expected, 77,
                                                  memory_order_acq_rel, memory_order_relaxed)) {}
    show(atomic_load(&counter));
    show(atomic_exchange(&counter, 6));
    show(atomic_load_explicit(&other, memory_order_acquire));
    show(atomic_fetch_add(&counter, 2));
    show(atomic_fetch_sub_explicit(&counter, 1, memory_order_relaxed));
    show(atomic_fetch_or(&counter, 8));
    show(atomic_fetch_and(&counter, 12));
    show(atomic_fetch_xor(&counter, 1));
    show(counter);
    puts("");
    int *old = atomic_exchange(&s.cursor, data + 4);
    atomic_store_explicit(&s.cursor, data + 2, memory_order_release);
    show(*old);
    show(*atomic_load(&s.cursor));
    atomic_store(&s.ratio, 2.25);
    printf("%g ", atomic_exchange(&s.ratio, 1));
    printf("%g ", atomic_load(&s.ratio));
    show(atomic_flag_test_and_set(&flag));
    show(atomic_flag_test_and_set_explicit(&flag, memory_order_acquire));
    atomic_flag_clear(&flag);
    show(atomic_flag_test_and_set(&flag));
    atomic_thread_fence(memory_order_seq_cst);
    show(atomic_is_lock_free(&counter) && kill_dependency(1));
    puts("");
    return 0;
}
