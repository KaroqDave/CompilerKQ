// expect-error: 5:7: error: cannot modify a const object
enum E { A, B };
int main(void) {
    const enum E e = A;
    e = B;
    return 0;
}
