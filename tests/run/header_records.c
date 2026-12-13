#include <ctype.h>
#include <locale.h>
#include <time.h>
#include <sys/resource.h>

int main(void) {
    struct tm t = {.tm_year = 124, .tm_mon = 1, .tm_mday = 29};
    char date[16];
    struct rusage r;
    if (getrusage(RUSAGE_SELF, &r) || r.ru_utime.tv_usec < 0) return 1;
    if (strftime(date, sizeof date, "%Y", &t) != 4) return 2;
    return !isdigit(date[0]) || !isalpha('x') || localeconv()->decimal_point[0] != '.';
}
