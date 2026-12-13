struct S { int a; };
enum { VALUE = 3 };

int main(void) {
    if (sizeof(struct S { long b; })) {
        if (sizeof(struct S) != 8) return 1;
    }
    if (sizeof(struct S) != 4) return 2;
    if (1) (void)sizeof(enum { VALUE = 5 });
    else (void)sizeof(enum { VALUE = 6 });
    if (VALUE != 3) return 3;
    while (sizeof(enum { VALUE = 7 })) {
        if (VALUE != 7) return 4;
        break;
    }
    int n = 0;
    do n += sizeof(enum { VALUE = 8 }); while (VALUE != 3 && n < 8);
    if (n != 4) return 6;
    switch (sizeof(enum { VALUE = 9 })) {
    default: if (VALUE != 9) return 5;
    }
    return VALUE != 3;
}
