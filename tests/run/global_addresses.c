struct Entry;
struct Entry *first;
struct Entry { char tag; int n; struct Entry *next; } table[3];
int *field = &table[1].n;
int sum = (2 + 3) * 7 - 1;
char label[] = "ab" "cd";
char *middle = &label[3] - 1;
char *hello = "Hello";
int *p = 1 - 1;

int main(void) {
    char copy[] = "hello";
    copy[0] = hello[0];
    if (copy[0] != 'H' || copy[5] || label[4] || *middle != 'c') return 1;
    if (first || p || table[0].tag || table[2].next) return 2;
    first = table;
    first->next = first + 1;
    *field = 8 + sum;
    return first->next->n;
}
