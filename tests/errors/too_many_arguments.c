// expect-error: 3:25: error: 'one' takes 1 argument, but 3 were given
int one(int a) { return a; }
int main(void) { return one(1, 2, 3); }
