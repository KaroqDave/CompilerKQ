#define SCALE 3
struct item { int price; };
typedef struct item Item;
extern int total;
int value(Item *p) { return p->price * SCALE; }
int total;
int read_total(void) { return total; }
int main(void) {
    Item item = { 7 };
    return value(&item) + read_total();
}
