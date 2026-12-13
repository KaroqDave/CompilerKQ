// expect-error: 2:1: error: #pragma scalar_storage_order is not supported
#pragma scalar_storage_order big-endian
int main(void) { return 0; }
