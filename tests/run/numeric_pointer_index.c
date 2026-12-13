int main(void) {
    int values[10];
    int *p = values + 8;
    long offset = -5;
    p += offset;
    if (p != values + 3 || sizeof(values - p) != sizeof(long)) return 1;
    if (values - p != -3L || p - values != 3L) return 2;
    p -= -2;
    if (p != values + 5 || p + offset != values) return 3;
    if (p-- != values + 5 || --p != values + 3) return 4;
    char *start = (char *)&values;
    char *end = start + sizeof values;
    if (start - end != -(long)sizeof values) return 5;
    return 0;
}
