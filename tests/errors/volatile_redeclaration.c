// expect-error: 4:16: error: conflicting types for 'x'
extern volatile int x;
int main(void) {
    extern int x;
    return 0;
}
