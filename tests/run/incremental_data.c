int local(void) {
    static int value = 39;
    return ++value;
}
int text(void) { return "ab"[0] - 'a'; }
int external(void) {
    extern int value;
    return value;
}
int value = 2;
int main(void) { return local() + text() + external(); }
