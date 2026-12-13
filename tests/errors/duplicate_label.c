// expect-error: 4:5: error: duplicate label 'done'
int main(void) {
    { done: ; }
    done: return 0;
}
