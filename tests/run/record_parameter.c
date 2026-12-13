struct Pair { long n; int count; };
struct Small { char data[3]; };
struct Large { long a[3]; };

int calls;
int index_once(void) { return calls++; }

int take(struct Small first, struct Pair p, int a, int b, struct Pair stack,
         int last, struct Large large, int tail) {
    p.count += stack.count;
    large.a[1]++;
    return first.data[2] + p.n + p.count + a + b + stack.n + last + large.a[1] + tail;
}

int main(void) {
    struct Small s = {"ab"};
    struct Pair pairs[2] = {{13, 7}, {11, 3}};
    struct Large l = {{1, 2, 3}};
    int (*fn)(struct Small, struct Pair, int, int, struct Pair, int, struct Large, int) = take;
    int result = fn(s, pairs[index_once()], 2, 1, pairs[1], 4, l, 6);
    if (calls != 1 || pairs[0].count != 7 || l.a[1] != 2) return 1;
    return result;
}
