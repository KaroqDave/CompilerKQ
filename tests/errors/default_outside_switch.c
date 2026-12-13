// expect-error: 4:5: error: 'default' outside of a switch
int main(void) {
    switch (0) {}
    default: return 1;
}
