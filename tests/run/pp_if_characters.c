#define LETTER 'A'
#if LETTER != '\101' || LETTER + 1 != '\x42' || '\n' != 10
#error Character constants must be decoded in preprocessing expressions
#endif
#if '\xff' != -1 || '\'' != 39 || '\\' != 92
#error Ordinary character constants use signed char
#endif
int main(void) { return LETTER; }
