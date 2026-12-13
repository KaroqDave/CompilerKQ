// glibc initialises __environ even when only environ is imported.
extern char **environ;

int main(void) {
    return environ == 0;
}
