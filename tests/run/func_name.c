#include <string.h>

const char *name(void) {
    _Static_assert(sizeof(__func__) == 5, "function name includes terminator");
    return __func__;
}

int main(void) {
    return name() != name() || strcmp(name(), "name") || strcmp(__func__, "main");
}
