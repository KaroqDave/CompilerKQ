int last(int a[][3], int i);
int last(int (*rows)[3], int i) {
    return i[rows][2];
}

int main(void) {
    int a[2][1 + 2];
    int (*p)[3] = &a[0];
    int (*whole)[2][3] = &a;
    (*whole)[0][2] = 40;
    (++p)[0][2] = 2;
    return last(a, 0) + last(a, 1);
}
