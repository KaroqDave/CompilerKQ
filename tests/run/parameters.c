int countdown(int n) {
    int steps = 0;
    while (n > 0) {         // a parameter is a variable like any other
        n -= 3;
        steps++;
    }
    return steps;
}

int swap_sub(int a, int b) {
    int t = a;
    a = b;
    b = t;
    return a - b;
}

int shadowed(int a) {
    {
        int a = 100;
        a++;
    }
    return a;
}

int main(void) {
    if (countdown(10) != 4) return 1;
    if (swap_sub(10, 3) != -7) return 2;
    if (shadowed(5) != 5) return 3;
    int n = 9;
    countdown(n);
    return n;               // the callee changed its own copy
}
