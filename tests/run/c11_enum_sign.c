enum E { A, B };
enum E e = A;
typedef enum { FIRST = 1, NEG = -1 } Signed;
int main(void) {
    Signed n = NEG;
    if (e - 1 < 0 || A - 1 >= 0 || n >= 0) return 1;
    { enum E { C = -2 }; enum E t = C; if (t >= 0) return 2; }
    enum E t = B;
    return t - 2 < 0;
}
