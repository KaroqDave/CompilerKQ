#include <stdio.h>
#include "util.h"

static int twice(int x)
{
    return x * 2;
}

int main(void)
{
    int total = 0;
    for (int i = 0; i < 2; i++) {
        total += twice(i);
        if (total > 100)
            total = 0;
    }
    int j = 0;
    while (j < 2)
        j++;
    do {
        j--;
    } while (j > 0);
    total += visit(total, twice);
    printf("total %d\n", total);
    return 0;
}
