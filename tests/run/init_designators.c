struct Row { int cells[3]; int last; };
struct Row rows[] = {
    [2].cells[1] = 7, 9, 11,
    [0] = {{1}, 2},
    [1].last = 3,
};

int main(void) {
    if (sizeof rows != 3 * sizeof(struct Row)) return 1;
    if (rows[0].cells[2] || rows[0].last != 2 || rows[1].last != 3) return 2;
    if (rows[2].cells[0] || rows[2].cells[1] != 7) return 3;
    if (rows[2].cells[2] != 9 || rows[2].last != 11) return 4;
    int grid[][3] = {1, 2, 3, 4, [2][1] = rows[1].last, 6, 8};
    if (sizeof grid != 12 * sizeof(int)) return 5;
    if (grid[1][0] != 4 || grid[1][2] || grid[2][0]) return 6;
    if (grid[2][1] != 3 || grid[2][2] != 6 || grid[3][0] != 8) return 7;
    return grid[3][1];
}
