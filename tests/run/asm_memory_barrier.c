#define barrier() asm volatile ("" ::: "memory")
static int *state;

int main(void) {
    int value = 40;
    state = &value;
    barrier();
    *state += 2;
    asm volatile ("" : : : "memory");
    return value;
}
