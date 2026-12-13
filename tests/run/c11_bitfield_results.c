struct S { long n:20; unsigned b:3; } s;

int main(void) {
    long a = (s.n = -5);
    long b = (0, s.n);
    long c = s.n--;
    long d = ++s.n;
    long e = (s.n += 1);
    if (a != -5 || b != -5 || c != -5 || d != -5 || e != -4) return 1;
    if ((s.b = 0) - 1 > 0 || (0, s.b) - 1 > 0) return 2;
    if (s.b++ - 1 > 0 || --s.b - 1 > 0 || (s.b += 0) - 1 > 0) return 3;
    if (sizeof(s.b = 1) != 1 || sizeof(s.n++) != 4) return 4;
    switch (s.n) {
    case -4: return 0;
    default: return 5;
    }
}
