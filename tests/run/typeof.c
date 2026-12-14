int main(void) {
    long data[3] = {1, 2, 3};
    int i = 0;
    typeof(data[i++]) x = 40;
    __typeof__(data) copy = {1, 2};
    typeof(unsigned long) y = sizeof(copy);
    return i == 0 && y == sizeof(data) ? x + copy[1] : 0;
}
