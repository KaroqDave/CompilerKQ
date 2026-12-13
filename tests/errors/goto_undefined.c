// expect-error: 4:10: error: undefined label 'done'
int f(void) { done: return 1; }
int main(void) {
    goto done;
    goto other;
}
