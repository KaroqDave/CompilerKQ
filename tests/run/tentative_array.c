int a[];
int b[];
int *p = b;
int b[3];
int main(void) {
    if (a[0] || p[2]) return 1;
    b[2] = 42;
    return p[2];
}
