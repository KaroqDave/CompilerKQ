// expect-error: 5:10: error: duplicate case value
int main(void) {
    switch (0U) {
    case -1: return 1;
    case 0xffffffffU: return 2;
    }
}
