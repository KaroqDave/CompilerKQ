int main(void) {
    int a[4];
    void *start = a;
    void *p = start + 7;
    p++;
    return p - start;
}
