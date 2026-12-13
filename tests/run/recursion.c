int factorial(int n) {
    if (n <= 1) return 1;
    return n * factorial(n - 1);
}

int fib(int n) {
    if (n < 2) return n;
    return fib(n - 1) + fib(n - 2);
}

int gcd(int a, int b) {
    return b == 0 ? a : gcd(b, a % b);
}

int ackermann(int m, int n) {
    if (m == 0) return n + 1;
    if (n == 0) return ackermann(m - 1, 1);
    return ackermann(m - 1, ackermann(m, n - 1));
}

int depth(int n) {
    return n == 0 ? 0 : 1 + depth(n - 1);
}

int main(void) {
    if (factorial(10) != 3628800) return 1;
    if (fib(20) != 6765) return 2;
    if (gcd(1071, 462) != 21) return 3;
    if (ackermann(2, 3) != 9) return 4;
    if (depth(10000) != 10000) return 5;
    return fib(12);
}
