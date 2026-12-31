#define BASE 30
#define WIDE
#define LIMIT 1
#include "pp/replay_config.h"
#include "pp/replay_config.h"
int configure(const struct config *from, unsigned long size) {
    return from->value + (size == sizeof *from) + JOIN(SEC, OND);
}
int main(void) {
    struct config c = {.value = WIDTH(LIMIT)};
    return configure(&c, sizeof c) + after_warning;
}
