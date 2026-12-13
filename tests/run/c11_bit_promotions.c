struct Flags { unsigned x:3; signed y:5; };
int main(void) {
    struct Flags f = { 2, -3 };
    int r = (f.x - 4 < 0) + (f.y < -1) * 2;
    return r + (f.x++ == 2) * 4;
}
