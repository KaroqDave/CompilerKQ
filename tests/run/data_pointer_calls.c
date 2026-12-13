int *advance(int **cursor, int a, char b, int c, int d, int e, int *end, char step);

int main(void) {
    int values[5];
    int *p = values;
    int *end = values + 5;
    *advance(&p, 2, -3, 5, 7, 11, end, 2) = 31;
    if (p != &values[2] || values[0] != 22 || *p != 31) return 1;
    int *q = advance(&p, 0, 0, 0, 0, 0, end, -1);
    if (q != values + 1 || q != p || values[2] != 0) return 2;
    if (advance(&p, 1, 2, 3, 4, 5, end, 4) != 0) return 3;
    if (p != end || values[1] != 15) return 4;
    return 0;
}

int *advance(int **cursor, int a, char b, int c, int d, int e, int *end, char step) {
    **cursor = a + b + c + d + e;
    *cursor += step;
    return *cursor == end ? 0 : *cursor;
}
