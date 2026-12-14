// expect-error: 3:18: error: incomplete object type
struct A f(void);
int main(void) { f(); }
