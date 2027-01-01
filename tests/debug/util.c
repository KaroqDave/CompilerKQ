#include "util.h"
#line 100 "gen.y"
int visit(int n, int (*f)(int))
{
    int r = inc(n);
    return f(r)
        + 1;
}
