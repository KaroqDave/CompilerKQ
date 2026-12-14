// expect-error: 5:12: error: use of undeclared variable 'missing'
#include <assert.h>

int main(void) {
    assert(missing);
    return 0;
}
