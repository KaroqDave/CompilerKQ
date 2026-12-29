#ifdef EDITS
#include "config.h"
#include "operation.h"
#else
#define ADD 2
struct pair { int x, y; };
static inline int pick(struct pair *p) { return p->x + ADD; }
#endif
int main(void) {
    struct pair p = {40, 30};
    return pick(&p);
}
