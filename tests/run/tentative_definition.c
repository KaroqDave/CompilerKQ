int x;
int *p = &x;
static int table[2];
int *q = &table[1];
int read(void) { return x + table[1]; }
int x = 5;
int x;
static int table[] = {7, 37};
int main(void) {
    if (*p != 5 || *q != 37 || read() != 42) return 1;
    *p = 6;
    return read();
}
