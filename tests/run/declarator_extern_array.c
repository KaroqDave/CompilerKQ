extern int values[];
extern int values[2];
int values[] = { 11, 31 };

int main(void) {
    extern int values[];
    if (sizeof values != 2 * sizeof(int)) return 1;
    return values[0] + values[1];
}
