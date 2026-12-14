static int forward(int jump) {
    if (jump) goto inside;
    return 1;
    if (0) {
inside:
        return 2;
    }
    return 3;
}

int main(void) {
    switch (forward(1)) {
    case 1: return 1;
    if (0) {
    case 2: return forward(0) + 41;
    }
    default: return 3;
    }
}
