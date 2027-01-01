#define CHECKED(x) ({ _Static_assert(sizeof(x) == 4, "size"); (x); })
#define barrier() ({ __asm__ __volatile__("" ::: "memory"); })

int main(void) {
    int n = 3;
    barrier();
    int m = ({ asm(""); __asm volatile("" : : : "memory"); __extension__ _Static_assert(1, ""); n + 1; });
    ({ n++; _Static_assert(1, "last"); });
    return CHECKED(n) - m;
}
