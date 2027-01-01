static inline __attribute__((unused)) void wait(void) {
    __asm__ __volatile__ ("pause");
    __asm("pause" : : : "memory");
    __builtin_ia32_pause();
}

int main(void) {
    __volatile__ int n = 3;
    static __const__ __typeof(n) m = 4;
    asm volatile ("");
    for (int i = 0; i < 3; i++) asm ("" : : : "cc", "memory");
    wait();
    __asm__ volatile ("" ::: "memory");
    return n + m;
}
