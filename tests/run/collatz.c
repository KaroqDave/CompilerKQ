int steps(int n) {
    int count = 0;
    while (n != 1) {
        if (n % 2 == 0)
            n /= 2;
        else
            n = 3 * n + 1;
        count++;
    }
    return count;
}

int main(void) {
    int longest = 0, best = 0;
    for (int n = 1; n < 100; n++) {
        int s = steps(n);
        if (s > longest) {
            longest = s;
            best = n;
        }
    }
    if (steps(27) != 111) return 1;
    return best + longest;      // 97 + 118
}
