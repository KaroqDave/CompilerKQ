// expect-error: 8:12: error: use of undeclared variable 'missing'
#if 0
    "skipped
#endif

/* empty line and comment before this declaration */
int main(void) {
    return missing; /* trailing comment */
}
