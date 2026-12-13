// expect-error: 3:25: error: unterminated string literal
#define STR(x) #x
int main(void) { return STR(\)[0]; }
