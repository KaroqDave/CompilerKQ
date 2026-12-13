int count(int n) {
    int total = 0;
    int rounds = (n + 2) / 3;
    switch (n % 3) {
    case 0: do {
                total += 4;
    case 2:     total += 2;
    case 1:     total += 1;
            } while (--rounds);
    }
    return total;
}

int main(void) {
    return count(4) + count(5) + count(6);
}
