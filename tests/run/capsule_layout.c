#include "pp/capsule_layout.h"
int plain(int x) { return x + 1; }
int size(void) { return sizeof(Alias); }
int node(struct Node *n) { return n->next == 0; }
int through(void) { return shared.first; }
int color(void) { return Green; }
int call(void) { return plain(Offset); }
int main(void) {
    shared.first = 30;
    struct Node last = {0};
    return through() + call() + node(&last) + color() + (size() > 0) * 5;
}
