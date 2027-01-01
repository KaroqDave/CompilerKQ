// expect-error: 2:26: error: undefined label 'out'
void *f(void) { return &&out; }
