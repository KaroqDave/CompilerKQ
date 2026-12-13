int main(void) {
    int a, b, c;
    a = b = c = 5;                 // right to left
    if (a != 5 || b != 5 || c != 5) return 1;
    if ((a = 7) != 7) return 2;    // an assignment has its new value
    a = a + 1;
    if (a != 8) return 3;

    a += 2;   if (a != 10) return 4;
    a -= 3;   if (a != 7) return 5;
    a *= 6;   if (a != 42) return 6;
    a /= 5;   if (a != 8) return 7;
    a %= 5;   if (a != 3) return 8;
    a <<= 4;  if (a != 48) return 9;
    a >>= 2;  if (a != 12) return 10;
    a &= 10;  if (a != 8) return 11;
    a |= 3;   if (a != 11) return 12;
    a ^= 6;   if (a != 13) return 13;

    b = 1;
    a += b += 2;                   // b becomes 3, then a becomes 16
    if (a != 16 || b != 3) return 14;
    a -= b * 2 + c;                // the whole right side is computed first
    if (a != 5) return 15;
    a *= a;
    if (a != 25) return 16;
    (a) = 4;                       // a variable in parentheses is still one
    c = (a += 1) * 2;
    return 100 + a + c;         // clear of the codes above
}
