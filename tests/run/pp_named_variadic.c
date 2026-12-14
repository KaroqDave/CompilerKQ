#define GROUP(tag, fields...) struct tag { fields }
#define CALL(fn, args...) fn(args)
#define TEXT(words ...) #words

GROUP(pair, int x, y;);
int sum(int x, int y) { return x + y; }

int main(void) {
    struct pair p = {12, 30};
    return CALL(sum, p.x, p.y) + (TEXT(a, b)[1] != ',');
}
