struct Point { int x, y; };
struct Point *origin = &(struct Point){.y = 6};
int *cursor = (int[]){9, 10, 11} + 1;

int main(void) {
    if (origin->x || origin->y != 6 || *cursor != 10) return 1;
    int calls = 0;
    if (0 && (int){++calls}) return 2;
    if (sizeof (int[]){++calls, 0} != 2 * sizeof(int) || calls) return 3;
    int *p = &(int){++calls};
    if (calls != 1 || *p != 1) return 4;
    struct Point *q = &(struct Point){*p, (int[]){5, 6}[0]};
    q->x += 2;
    if (q->x != 3 || q->y != 5) return 5;
    int sum = 0;
    for (int i = 0; i < 4; ++i) sum += (struct Point){.x = ++calls}.x;
    return sum != 14 || calls != 5;
}
