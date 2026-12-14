#define _GNU_SOURCE
#define SYSLOG_NAMES
#include <stddef.h>
#include <syslog.h>
#include <sys/random.h>
#include <arpa/nameser.h>
#include <stdio.h>
int main(void) {
    printf("%s %d %s %zu %zu\n", prioritynames[0].c_name, prioritynames[0].c_val,
        facilitynames[0].c_name, sizeof(&getrandom), sizeof(&ns_get16));
}
