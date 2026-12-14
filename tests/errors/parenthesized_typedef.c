// expect-error: 4:20: error: expected an expression, found ')'
typedef int T;
int main(void) {
    return (T)(1 + );
}
