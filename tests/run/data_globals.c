int count = 17;
int *counter = &count;
char name[5] = "kqcc";
char *tail = name + 2;
int table[3000];
int *last = &table[2999];
int **slot = &last;
int *empty = 0;

int update(int value) {
    **slot = value + *counter;
    (*counter)++;
    return table[2999];
}

int main(void) {
    if (empty || count != 17 || *counter != 17) return 1;
    for (int i = 0; i < 3000; i++) {
        if (table[i]) return 2;
        table[i] = i;
    }
    if (*last != 2999 || last - table != 2999) return 3;
    if (update(25) != 42 || count != 18) return 4;
    if (*tail != 'c' || tail[2]) return 5;
    *tail = 'C';
    if (name[2] != 'C') return 6;
    int count = 7;
    if (update(count) != 25 || *counter != 19 || count != 7) return 7;
    return 0;
}
