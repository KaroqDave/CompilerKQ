static int a[4] = { 3, 5, 7, 9 };
static void *ptr = a + 3;
int main(void) {
    int *p = ptr;
    unsigned long addr = (unsigned long)p;
    long index = -2;
    return ((int *)addr)[index] + (p - a) + sizeof(p - a);
}
