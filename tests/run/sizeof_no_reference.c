extern int missing;
static int unused(void);
int n = sizeof (int *){ &missing };
int m = sizeof (int (*[])(void)){ unused };
int main(void) {
    if (sizeof unused() != sizeof(int)) return 1;
    if (sizeof __func__ != 5 || __func__[0] != 'm') return 2;
    return n + m;
}
