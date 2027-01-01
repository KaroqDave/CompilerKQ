static __thread int n = 5, zero;

int main(void) {
    n += 2;
    return n + zero;
}
