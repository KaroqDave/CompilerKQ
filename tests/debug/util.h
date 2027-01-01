#pragma once
static inline int inc(int x)
{
    x++;
    return x;
}
int visit(int n, int (*f)(int));
