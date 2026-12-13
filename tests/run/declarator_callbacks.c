typedef int Unary(int);
typedef Unary *Callback;

Unary plus_one, twice;
int plus_one(int n) { return n + 1; }
int twice(int n) { return n * 2; }

int apply(int (int), int);
int apply(int callback(int), int x) { return callback(x); }

int main(void) {
    int (*ops[2])(int) = { plus_one, &twice };
    Callback *p = ops;
    if ((*p)(4) != 5 || (*ops[1])(4) != 8) return 1;
    if (sizeof(int (*[2])(int)) != sizeof ops) return 2;
    return apply(p[1], apply(ops[0], 20));
}
