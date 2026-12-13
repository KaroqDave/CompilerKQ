void set(int *p) {
    if (*p) return;
    *p = 42;
}
int main(void) {
    int x = 0;
    set(&x);
    set(&x);
    return x;
}
