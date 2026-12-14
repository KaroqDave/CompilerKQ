// expect-error: 3:19: error: expected an initialized integer in statement expression
int main(void) {
    return ({ int x; x; });
}
