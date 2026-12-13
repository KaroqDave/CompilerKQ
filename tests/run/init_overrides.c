struct Pair { int *p; int v; };
struct Item { struct Pair pair; int n; };
int number = 7;
struct Item item = {.pair = {&number, 8}, .n = 2, .pair = {.v = 5}};

int main(void) {
    if (item.pair.p || item.pair.v != 5 || item.n != 2) return 1;
    int a[][3] = {{1, 2, 3}, {4, 5}, [0] = {[1] = number}};
    if (a[0][0] || a[0][1] != 7 || a[0][2] || a[1][1] != 5) return 2;
     struct Item local = {.pair = {.v = item.pair.v}, .pair.p = &number};
    return *local.pair.p != 7 || local.pair.v != 5 || local.n;
}
