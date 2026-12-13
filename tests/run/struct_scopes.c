struct Item { int value; } global;

int main(void) {
    global.value = 7;
    struct Item local = global;
    {
        struct Item { char value; char space[200]; } array[3];
        struct Item *p = array;
        p[1].value = 4;
        p++;
        if (p->value != 4 || p - array != 1) return 1;
        (*p).space[199] = 12;
        if (array[1].space[199] != 12) return 2;
    }
    struct Item other = local;
    other.value = 35;
    struct { char mark; int n; } a, b;
    a.mark = 'X';
    a.n = other.value;
    if ((b = a).mark != 'X') return 3;
    return (b.n ? other : local).value + local.value;
}
