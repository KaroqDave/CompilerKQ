int main(void) {
    ;
    ;;
    {}
    { ; }
    {{{ int x = 1; x++; }}}
    int n = 5;
    n;                  // an expression with nothing to do
    5;
    if (n) ; else ;
    while (n--) ;
    for (;n < 3; n++) {}
    int unused;
    int a = 1, b, c = a + 1;
    b = c;
    return a + b + c + n;
}
