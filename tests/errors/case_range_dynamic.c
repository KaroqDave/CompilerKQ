// expect-error: 2:41: error: expected an integer constant expression after 'case'
void f(int n) { switch (n) { case 2 ... n:; } }
