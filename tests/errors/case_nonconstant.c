// expect-error: 5:10: error: expected an integer constant expression after 'case'
int main(void) {
    int n = 1;
    switch (n) {
    case n: return 0;
    }
}
