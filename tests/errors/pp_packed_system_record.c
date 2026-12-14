// expect-error: 3:25: error: incomplete object type
#include <net/ethernet.h>
int main(void) { return sizeof(struct ether_header); }
