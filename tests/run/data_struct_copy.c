struct Item {
    char kind;
    int value;
    char suffix;
};

struct Record {
    char prefix;
    struct Item items[2];
    int *link;
    char last;
};

struct Record records[3];

int main(void) {
    struct Record *p = records + 1;
    p->prefix = 'R';
    for (int i = 0; i < 2; i++) {
        p->items[i].kind = 'a' + i;
        p->items[i].value = 40 + i;
        p->items[i].suffix = -1 - i;
    }
    p->link = &p->items[0].value;
    p->last = '!';
    struct Record local;
    local = records[2] = *p;
    *p = *p;
    *local.link += 2;
    if (local.items[0].value != 40 || records[2].items[0].value != 40) return 1;
    if (*records[2].link != 42 || p->prefix != 'R' || p->last != '!') return 2;
    if (local.items[1].kind != 'b' || local.items[1].suffix != -2) return 3;
    records[0].items[1] = local.items[0];
    if (records[0].items[1].value != 40 || records[0].items[0].value != 0) return 4;
    p++;
    if (p - records != 2 || p->last != '!' || local.prefix != 'R') return 5;
    return 0;
}
