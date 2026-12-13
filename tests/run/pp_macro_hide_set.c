int first = 3;
int fourth = 5;

#define first second
#define second third
#define third fourth
#define fourth fifth
#define fifth first
#define PASS(x) x

int cycle(void) {
    return PASS(first) + PASS(fourth);
}

#undef fourth
#define fourth 17

int main(void) {
    return cycle() + PASS(first);
}
