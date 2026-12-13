// expect-error: 3:25: error: 'none' takes 0 arguments, but 1 was given
int none();
int main(void) { return none(1); }
int none(void) { return 0; }
