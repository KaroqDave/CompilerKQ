// expect-error: 6:16: error: expected an expression, found type name 'value'
int main(void) {
    int value = 5;
    {
        typedef int value;
        return value;
    }
}
