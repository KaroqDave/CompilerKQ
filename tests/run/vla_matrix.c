static int last(int m, int a[][m]) { return a[2][m-1]; }

static int row(int n, int m, int a[n][m], int i) {
    int (*p)[m] = a;
    int j = 0;
    ++m;
    if (sizeof a[j++] != 20 || j != 1) return -1;
    p += i;
    if (p - a != i || &a[i][0] != *p) return -2;
    int value = (*p--)[3];
    if (++p != &a[i]) return -3;
    return value;
}

int main(void) {
    int m = 5, n = 3;
    int a[n][m];
    typedef int Row[m];
    Row b[2];
    if (sizeof a != 60 || sizeof b != 40 || sizeof(Row) != 20) return 1;
    for (int i = 0; i < n; ++i)
        for (int j = 0; j < m; ++j) a[i][j] = i * 10 + j;
    b[0][1] = row(n, m, a, 2);
    return b[0][1] != 23 || last(m, a) != 24;
}
