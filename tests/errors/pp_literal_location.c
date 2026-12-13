// expect-error: 4:13: error: unknown escape sequence '\q'
#define LITERAL "\q"
int main(void) {
    return LITERAL[0];
}
