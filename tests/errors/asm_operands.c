// expect-error: 3:5: error: only an empty asm memory barrier is supported
int main(void) {
    asm volatile ("" : : "r"(1) : "memory");
}
