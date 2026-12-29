extern int puts(const char *text);

int main(void) {
    return puts("Hello from kqcc") < 0;
}
