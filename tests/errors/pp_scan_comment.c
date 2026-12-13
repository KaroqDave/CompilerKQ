// expect-error: 4:5: error: unterminated comment
#define VALUE 42
int main(void) { \
    /*123456789012345*
    / return VALUE; }
