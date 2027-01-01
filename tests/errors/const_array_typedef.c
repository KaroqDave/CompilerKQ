// expect-error: 5:12: error: cannot modify a const object
typedef int Row[2];
const Row row = {1, 2};
int main(void) {
    row[1] = 2;
    return 0;
}
