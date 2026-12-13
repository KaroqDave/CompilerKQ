int fill(int *row, int n, int start) {
    for (int i = 0; i < n; i++) row[i] = start + i;
    return row[n - 1] + 1;
}

int main(void) {
    int matrix[3][4];
    int *rows[3];
    int n = 1;
    for (int i = 0; i < 3; i++) {
        n = fill(matrix[i], 4, n);
        rows[2 - i] = matrix[i];
    }
    if ((matrix + 3) - matrix != 3 || (*(matrix + 1))[3] != 8) return 1;
    int **p = rows;
    if (*p++ != matrix[2] || **p != 5) return 2;
    int i = 1;
    rows[i++][2] += fill(matrix[0], 4, 20);
    if (i != 2 || matrix[1][2] != 31) return 3;
    if (rows[2][3] != 23 || rows[0][1] != 10) return 4;
    return 0;
}
