#include "pp/replay_outer.h"
#include "pp/replay_inner.h"
#ifndef OUTER_H
#error missing outer guard
#endif
int main(void) {
    Points answer = 40 + EXTRA;
    return INNER_H ? answer : 0;
}
