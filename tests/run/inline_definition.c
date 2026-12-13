inline int sq(int x) { return x * x; }
extern inline int sq(int x);
int twice(int x);
inline int twice(int x) { return x + x; }
static inline int add(int x) { return x + 1; }
int main(void) { return add(sq(5) + twice(8)); }
