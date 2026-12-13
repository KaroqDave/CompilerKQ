int main(void) {
    int total = 0;
    for (int i = 0; i < 4; ++i) {
        switch (i) {
        case 0:
        case 1:
            switch (i) {
            case 0: continue;
            default: total += 2; break;
            }
            total += 4;
            break;
        case 2:
            while (1) {
                total += 8;
                break;
            }
            total += 16;
            break;
        default: total += 32;
        }
        ++total;
    }
    return total;
}
