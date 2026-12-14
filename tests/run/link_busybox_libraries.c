// link: -lresolv
#include <arpa/nameser.h>
int main(void) {
    unsigned char data[] = {1, 42};
    return ns_get16(data) == 298 ? 42 : 1;
}
