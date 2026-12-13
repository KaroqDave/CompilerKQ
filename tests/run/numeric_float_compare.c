union DoubleBits { unsigned long bits; double value; };

int main(void) {
    float a = -3.25f, b = 1.5f;
    if (!(a < b) || !(b > a) || b <= a || a >= b) return 1;
    if ((a <= a) + (b >= b) + (a != b) + (b == a) != 3) return 2;
    double x = a, y = b;
    if (!(x < y && y > x && x != y) || x > y || y <= x) return 3;
    if ((x >= x) + (y <= y) + (x == a) != 3) return 4;
    double zero = 0.0;
    float minus = -zero;
    if (-zero || minus || !(!minus) || minus != zero || (_Bool)-zero) return 5;

    // Quiet NaN in the target's IEEE binary64 representation.
    union DoubleBits nan;
    nan.bits = 0x7ff8000000000001UL;
    x = nan.value;
    if (!x || !(_Bool)x || x == x || !(x != y)) return 6;
    if (x > y || x >= y || x < y || x <= y) return 7;
    a = x;
    if (!a || a == a || !(a != b) || b >= a || b < a) return 8;
    return 0;
}
