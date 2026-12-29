int add(int first, int second) { return first + second; }
int main(void) {
    int a = 999999999;
    int b = 010;
    unsigned high = 2147483648u;
    int v[2] = { 1, 2 };
    if (a / 100000000 != 9 || b != 8 || high >> 31 != 1) return 1;
    if ((v)[0] + (v)[1] != 3 || (a++) != 999999999) return 2;
    if ((a - 1000000000) || (b << 1) != 16) return 3;
    {
        int a = 34;
        if (add(a, b) != 42) return 4;
    }
    return add(a % 100, b) + 34;
}
