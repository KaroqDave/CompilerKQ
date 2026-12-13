int values[3], calls;
int *next(void) { return &values[calls++]; }
int twice(int n) { return 2 * n; }

int main(void) {
    *next() = twice(4);
    *next() += twice(5);
    (*next())++;
    if (calls != 3 || values[0] != 8 || values[1] != 10 || values[2] != 1) return 1;
    int *p = values;
    *p++ *= twice(3);
    if (p != values + 1 || values[0] != 48) return 2;
    int **q = &p;
    **q -= 4;
    return values[0] - values[1];
}
