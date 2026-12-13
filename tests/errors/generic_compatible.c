// expect-error: 5:21: error: duplicate generic association
int main(void) {
    int a[3];
    return _Generic(&a, int (*)[]: 1,
                    int (*)[3]: 2);
}
