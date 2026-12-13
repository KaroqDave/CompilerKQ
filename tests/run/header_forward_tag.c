struct tm;
typedef struct tm Calendar;

#include <stdlib.h>
#include <time.h>

int main(void) {
    Calendar date = {.tm_year = 124};
    char year[5];
    if (strftime(year, sizeof year, "%Y", &date) != 4) return 1;
    return strtol(year, 0, 10) != 2024;
}
