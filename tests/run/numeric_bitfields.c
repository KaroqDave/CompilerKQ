struct Fields {
    unsigned int guard : 5;
    signed int debt : 7;
    unsigned int count : 19;
    _Bool flag : 1;
};

struct Fields entries[2];

int main(void) {
    struct Fields *p = entries;
    p->guard = 29;
    p->debt = -37;
    p->count = 524287;
    p->flag = 2;
    if (p->guard != 29 || p->debt != -37 || p->count != 524287 || !p->flag) return 1;
    if (p->count++ != 524287 || p->count != 0) return 2;
    if ((p->count = 524290) != 2 || p->count != 2) return 3;
    if ((p->debt /= 3) != -12 || (p->debt += 1.5) != -10) return 4;
    if (p->debt-- != -10 || ++p->debt != -10 || p->debt != -10) return 5;
    if (!++p->flag || !p->flag-- || p->flag) return 6;
    if ((p++->count *= 400000) != 275712 || p != entries + 1) return 7;
    if (entries->guard != 29 || entries->count != 275712 || entries->debt != -10) return 8;
    if (p->guard || p->debt || p->count || p->flag) return 9;
    return 0;
}
