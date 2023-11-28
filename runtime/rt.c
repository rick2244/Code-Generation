// Cflat runtime functions.

#include <stdlib.h>
#include <string.h>
#include <stdio.h>

void _cflat_panic(const char * message) {
  fprintf(stderr, "%s\n", message);
  exit(1);
}

// The memory allocation function.  Current implementation just calls malloc,
// zero-initializes memory and panics if it runs out of memory.
void * _cflat_alloc(size_t size) {
  void * p = malloc(size);
  if (p) {
    memset(p, 0, size);
    return p;
  }

  _cflat_panic("Error: out of memory.");

  return NULL;  // this is unreachable.
}

// Print given 64-bit integer
void print(int64_t n) {
  printf("%ld\n", n);
}

// Print given 64-bit integer as a char
void printChar(int64_t n) {
  printf("%c", (char)(signed char)n);
}
