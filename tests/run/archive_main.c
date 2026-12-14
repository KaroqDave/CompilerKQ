// The linker tests also supply these definitions from archive members.
extern int base;
int value(void);
int (*read_value)(void) = value;

int main(void) {
    return base + read_value();
}

#ifndef SEPARATE
int base = 2;
int value(void) { return 40; }
#endif
