union Number { long n; double d; };

static union Number choose(int flag, union Number a, union Number b) {
    return flag ? a : b;
}

int main(void) {
    union Number x = {.n = 9000000000L};
    union Number y = {.d = 42.5};
    return choose(1, x, y).n == x.n && choose(0, x, y).d == y.d ? 42 : 1;
}
