int unused_before;
struct Record { int value; };
extern int unused_call(void);
int total;
int add(int amount) { return total + amount; }
typedef long UnusedType;
int read_value(struct Record *p) { return add(p->value); }
int main(void) {
    struct Record local_record;
    local_record.value = 40;
    total = 2;
    return read_value(&local_record);
}
