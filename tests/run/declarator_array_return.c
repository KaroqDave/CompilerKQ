int (*row(int rows[static 2][3], int i))[3] { return &rows[i]; }

int main(void) {
    int table[2][3] = { { 1, 2, 3 }, { 4, 5, 6 } };
    int (*(*get)(int (*)[3], int))[3] = row;
    if (sizeof(int (*(*)(int (*)[3], int))[3]) != sizeof get) return 1;
    (*get(table, 1))[2] = 42;
    return table[1][2];
}
