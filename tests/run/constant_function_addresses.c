int twice(int x) { return x * 2; }
int plus(int x) { return x + 1; }
int (*functions[2])(int) = { twice, &plus };
int (*chosen)(int) = (2.5 > 1.5) ? &twice : plus;
int (**last)(int) = functions + (3UL - 2UL);

int main(void) {
    if (*last != plus || chosen != functions[0]) return 1;
    return (*last)(chosen(20));
}
