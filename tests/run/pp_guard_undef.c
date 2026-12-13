#include "pp/guarded.h"
#include "pp/guarded.h"
#undef GUARDED_H
#define SECOND
#include "pp/guarded.h"
#include "pp/guarded.h"

int main(void) { return first + second; }
