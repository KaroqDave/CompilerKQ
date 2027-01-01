// A file can hold more of them than the nesting limit allows levels.
#define TEN(x) x x x x x x x x x x
#define MANY TEN(TEN(TEN(goto *next;)))

int f(int n) {
    void *next = &&end;
    TEN(MANY)
end:
    return n + 1;
}

int main(void) {
    void *next = &&end;
    MANY
end:
    return f(-1);
}
