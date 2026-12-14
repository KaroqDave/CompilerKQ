int n;
static void inc(void) { ++n; }
static void f(void) { return inc(); }
int main(void) { f(); return n; }
