struct Pair { int member; };
int counter;
int compute(int x) { return x + counter; }
int read_pair(struct Pair *p) { return compute(p->member); }
int main(void) {
    struct Pair value;
    counter = 2;
    value.member = 40;
    return read_pair(&value);
}
