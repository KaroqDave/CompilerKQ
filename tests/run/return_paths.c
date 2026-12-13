int find(int target) {
    for (int a = 0; a < 10; a++) {
        for (int b = 0; b < 10; b++) {
            if (a * b == target) return a * 10 + b;     // out of both loops
        }
    }
    return 255;
    return 1;           // never reached
}

int main(void) {
    if (find(63) != 79) return 1;
    if (find(97) != 255) return 2;
    return find(12);
}
