#define ARRAY(n, ...) (int[]){ n, ##__VA_ARGS__ }
#define LABEL(fmt, more...) (int[]){ fmt, ##more }
int main(void) {
    return sizeof ARRAY(17) + ARRAY(1,2,3)[2] + LABEL(3, 10)[1];
}
