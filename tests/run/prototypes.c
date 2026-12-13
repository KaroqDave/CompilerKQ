int is_odd(int n);
int is_even(int n) {
    if (n == 0) return 1;
    return is_odd(n - 1);
}
int is_odd(int n) {
    if (n == 0) return 0;
    return is_even(n - 1);
}

int add(int, int);              // names are optional in a prototype
int add(int a, int b);          // and a prototype may be repeated
int add(int x, int y) { return x + y; }
int add(int first, int second); // also after the definition

int never_called(int a);        // no definition is needed for this one

int nothing(void);
int nothing(void) { return 0; }

int main(void);

int main(void) {
    if (!is_even(10) || is_odd(10)) return 1;
    if (is_even(7) || !is_odd(7)) return 2;
    return add(3, 4) + nothing();
}
