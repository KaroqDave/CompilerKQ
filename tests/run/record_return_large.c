struct Result { long values[3]; };
struct Result make(int a, int b, int c, int d, int e, int f, int g) {
    return (struct Result){{a + b, c + d, e + f + g}};
}
struct Result add(struct Result a, struct Result b) {
    for (int i = 0; i < 3; i++) a.values[i] += b.values[i];
    return a;
}
int main(void) {
    struct Result a = make(1, 2, 3, 4, 5, 6, 7);
    a = add(a, make(7, 6, 5, 4, 3, 2, 1));
    return a.values[0] == 16 && a.values[1] == 16 && a.values[2] == 24 ? 42 : 1;
}
