int main(void) {
    int i = 3;
    int a[3][4];
    return sizeof 1 + sizeof(i++) + i + sizeof a + sizeof a[1] + sizeof(int (*)[3]);
}
