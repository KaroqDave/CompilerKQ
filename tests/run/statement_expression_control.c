int calls;
int next(void) { return calls++; }
int main(void) {
    int a = ({ int x; x = next(); if (!x) x = 20; x; });
    int b = ({ int x = next(); if (x < 0) x = 0; x; });
    return calls == 2 ? a + b : 0;
}
