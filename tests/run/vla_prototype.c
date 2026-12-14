#ifdef __STDC_NO_VLA__
#error variable length arrays disabled
#endif
int read_last(int, int, int [*][*]);
int read_last(int rows, int cols, int a[static rows][cols]) {
    return a[rows - 1][cols - 1];
}
int main(void) {
    int m = 3, n = 7;
    int a[m][n];
    void *p = a;
    ((int (*)[n])p)[2][6] = 42;
    return read_last(m, n, a);
}
