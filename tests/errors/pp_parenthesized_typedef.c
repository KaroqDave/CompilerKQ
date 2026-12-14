// expect-error: 6:21: error: expected a parenthesized type, found '('
#define GROUP(x) (x)
typedef int T;
int main(void) {
    int T = 3;
    return _Alignof GROUP(T);
}
