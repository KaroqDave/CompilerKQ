int main(void) {
    typedef void Action(int *);
    Action update;
    int n = 21;
    void (*const callback)(int *) = update;
    callback(&n);
    return n;
}

void update(int *p) { *p *= 2; }
