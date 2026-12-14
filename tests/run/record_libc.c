#include <stdlib.h>

int main(void) {
    div_t d = div(-17, 3);
    ldiv_t l = ldiv(10000000001L, 10L);
    return d.quot == -5 && d.rem == -2 && l.quot == 1000000000L && l.rem == 1 ? 42 : 1;
}
