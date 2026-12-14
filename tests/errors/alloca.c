// expect-error: 4:12: error: call to undeclared function 'alloca'
#include <alloca.h>
int main(void) {
    return alloca(16) == 0;
}
