// expect-error: 5:5: error: duplicate 'default' label
int main(void) {
    switch (0) {
    default: break;
    default: return 2;
    }
}
