struct Triple {
    char bytes[3];
};

struct Triple triples[4];

int main(void) {
    for (int i = 0; i < 4; i++) {
        for (int j = 0; j < 3; j++) {
            if (triples[i].bytes[j]) return 1;
            triples[i].bytes[j] = 10 * i + j;
        }
    }
    struct Triple *p = triples + 2;
    *p-- = triples[0];
    if (p - triples != 1 || p->bytes[2] != 12) return 2;
    if (triples[2].bytes[2] != 2 || triples[3].bytes[0] != 30) return 3;
    if (triples - (p + 2) != -3) return 4;
    return 0;
}
