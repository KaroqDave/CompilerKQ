typedef int finish;

int count(int n) {
    int again = 0;
    goto test;
again:
    ++again;
    if (again == 5) goto finish;
    {
    test:
        if (again < n) goto again;
    }
    return again;
finish:
    return 10;
}

int main(void) {
    finish n = count(3);
    goto finish;
    n = 0;
finish:
    return n + count(8);
}
