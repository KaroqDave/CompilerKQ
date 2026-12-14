typedef int Value;
static Value twice(Value);
Value input = 20;

int compute(void) {
    Value (*op)(Value) = twice;
    return op(input) + 2;
}

int main(void) { return compute(); }
static Value twice(Value n) { return n * 2; }
