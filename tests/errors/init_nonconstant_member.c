// expect-error: 4:11: error: global initializer must be a constant
int value;
int a[] = {
    [2] = value
};
