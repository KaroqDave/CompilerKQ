%:define Upper_case_name_1234567890(x) ((x) + 2) /* trailing comment */
#if 0
    #define unused 1
    #if 1
    #endif

    /* A comment spanning
       two physical lines. */
%:elif defined(Upper_case_name_1234567890)
    #define value Upper_case_name_1234567890(40)
#endif

int main(void) {
    return value;
}
