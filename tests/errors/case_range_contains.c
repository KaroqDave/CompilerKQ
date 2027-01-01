// expect-error: 2:44: error: duplicate case value
void f(int n) { switch (n) { case 5:; case -1 ... 6:; } }
