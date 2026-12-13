#define type(x) _Generic((x), int: 1, long: 2, unsigned long: 3, long long: 4, default: 5)
int main(void) {
    int i = 0;
    int k = type(i++);
    _Static_assert(sizeof(int) == 4, "int");
    _Generic(0, double: i, default: k) += 2;
    return i + k + 5 * type(1L + 1U) + 10 * type(sizeof(char)) + 20 * type(1LL);
}
