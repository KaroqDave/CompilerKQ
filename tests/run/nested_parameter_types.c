long add(int x, long y) { return x + y; }

long (*choose(int, long (*)(int, long), double))(int, long);
long (*choose(int n, long (*op)(int, long), double d))(int, long) {
    return n == d ? op : add;
}

int main(void) {
    long (*(*factory)(int, long (*)(int, long), double))(int, long) = choose;
    return factory(1, add, 1.0)(12, 30L);
}
