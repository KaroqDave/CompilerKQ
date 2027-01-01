// expect-error: 2:35: error: empty case range
void f(int n) { switch (n) { case 2 ... 1:; } }
