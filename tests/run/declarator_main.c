int main(int, char **);
int main(int argc, char *argv[]) {
    if (argc != 1 || !argv[0] || argv[argc]) return 1;
    return 42;
}
