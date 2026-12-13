// expect-error: 3:9: error: line splicing is not supported yet
int main(void) {
    /* *\
/ return 1; /* */
    return 2;
}
