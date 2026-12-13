// expect-error: 5:21: error: multiple matching generic associations
int main(void) {
    int (*p)[] = 0;
    return _Generic(p, int (*)[2]: 1,
                    int (*)[3]: 2);
}
