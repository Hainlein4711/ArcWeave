#ifndef ARCWEAVE_H
#define ARCWEAVE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Result buffer returned by ArcWeave C-ABI functions.
 * - error_code == 0: `ptr` holds `len` bytes of successful payload.
 * - error_code != 0: `ptr` holds `len` bytes of UTF-8 error message.
 * Every non-null buffer MUST be released with `arcweave_free_buffer`.
 */
typedef struct ArcWeaveBuffer {
    uint8_t* ptr;
    size_t len;
    int32_t error_code;
} ArcWeaveBuffer;

ArcWeaveBuffer arcweave_version(void);
ArcWeaveBuffer arcweave_list_generators_json(void);
ArcWeaveBuffer arcweave_import_profile_json(const uint8_t* bytes_ptr, size_t bytes_len);
ArcWeaveBuffer arcweave_generate_gcode(
    const char* spec_json_utf8,
    size_t spec_len,
    const char* machine_json_utf8,
    size_t machine_len,
    const char* materials_json_utf8,
    size_t materials_len
);
void arcweave_free_buffer(ArcWeaveBuffer buf);

#ifdef __cplusplus
}
#endif

#endif /* ARCWEAVE_H */
