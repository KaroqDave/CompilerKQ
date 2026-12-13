extern char **environ;
extern char **__environ;

int main(void) {
    return &environ != &__environ;
}
