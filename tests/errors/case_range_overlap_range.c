// expect-error: 2:50: error: duplicate case value
void f(int n) { switch (n) { case 2 ... 9:; case 0 ... 3:; } }
