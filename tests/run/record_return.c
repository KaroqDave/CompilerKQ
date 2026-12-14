struct Tiny;
struct Tiny change(struct Tiny);
struct Tiny { unsigned char bytes[3]; };
struct Tiny change(struct Tiny t) {
    t.bytes[1] += 7;
    return t;
}

struct Pair { long x, y; };
struct Pair combine(struct Tiny a, struct Tiny b) {
    return (struct Pair){a.bytes[1], b.bytes[1]};
}

int main(void) {
    struct Tiny x = {{1, 2, 3}}, y = {{4, 5, 6}};
    struct Tiny (*op)(struct Tiny) = change;
    struct Pair p = combine(op(x), change(change(y)));
    if (p.x != 9 || p.y != 19 || x.bytes[1] != 2) return 1;
    return op(y).bytes[1] + p.x + p.y + x.bytes[1];
}
