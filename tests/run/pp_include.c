#define PROJECT "pp/project.h"
#include PROJECT
#include "pp/project.h"
#include "pp/once.h"

int main(void) {
    return from_header(OFFSET) + other();
}
