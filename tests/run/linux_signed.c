#include <linux/vt.h>
#include <mtd/ubi-user.h>
#include <linux/rtnetlink.h>
#include <linux/input.h>
#include <stdio.h>
int main(void) {
    struct vt_mode mode = {.relsig = -1};
    printf("%zu %zu %zu %zu %d\n", sizeof(mode), sizeof(struct ubi_attach_req),
           sizeof(struct ndmsg), sizeof(struct input_event), mode.relsig);
}
