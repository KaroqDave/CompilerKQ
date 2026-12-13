int classify(int n) {
    int result = 0;
    switch (n++) {
        result = 100;
    case 0:
    case 1:
        result += 2;
        break;
    default:
        result += 4;
    case 1 ? 2 + 1 : 0:
        result += 8;
    }
    switch (n++) case 2: result += 16;
    return result + n;
}

int main(void) {
    return classify(0) + classify(1) + classify(2) + classify(3);
}
