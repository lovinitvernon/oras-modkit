/* make_ips.c - example oras-modkit mod: every shiny check says "shiny".
 *
 * Writes two Luma3DS code patches, one per game, from include/oras_mappings.h:
 *   out/000400000011C500/code.ips   Alpha Sapphire
 *   out/000400000011C400/code.ips   Omega Ruby
 *
 * The patch replaces the start of kIsShiny (code.bin, Atlas STATIC_VERIFIED: returns 1
 * when the XOR of the two 16-bit halves of its inputs is below 0x10) with
 *     mov r0, #1
 *     bx  lr
 * Those 8 bytes are this file's own ARM code, not the game's: the patch carries no game data.
 *
 * Build: cc -std=c99 -I../../include -o make_ips make_ips.c && ./make_ips
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "oras_mappings.h"

#if ORAS_KISSHINY_CONF == ORAS_GUESSED
#error "kIsShiny's address is only a guess; refusing to patch it"
#endif

/* ARM (A32), little endian. */
static const unsigned char kReturnTrue[8] = {
    0x01, 0x00, 0xA0, 0xE3, /* mov r0, #1 */
    0x1E, 0xFF, 0x2F, 0xE1, /* bx  lr     */
};

#if ORAS_KISSHINY_SIZE < 8
#error "kIsShiny is smaller than the replacement"
#endif

/* An IPS record: 3-byte big-endian file offset, 2-byte big-endian length, data.
 * Luma3DS applies code.ips to the decompressed code.bin, whose offset 0 is ORAS_CODE_BIN_BASE. */
static int write_ips(const char* path, unsigned long address, const unsigned char* data, unsigned len)
{
    unsigned long offset = address - ORAS_CODE_BIN_BASE;
    unsigned char rec[5];
    FILE* f;

    if (offset > 0xFFFFFFul || offset == 0x454F46ul /* "EOF" would end the file */) {
        fprintf(stderr, "%s: offset 0x%lX cannot be written in IPS\n", path, offset);
        return 1;
    }
    f = fopen(path, "wb");
    if (!f) {
        perror(path);
        return 1;
    }
    rec[0] = (unsigned char)(offset >> 16);
    rec[1] = (unsigned char)(offset >> 8);
    rec[2] = (unsigned char)offset;
    rec[3] = (unsigned char)(len >> 8);
    rec[4] = (unsigned char)len;
    fwrite("PATCH", 1, 5, f);
    fwrite(rec, 1, 5, f);
    fwrite(data, 1, len, f);
    fwrite("EOF", 1, 3, f);
    if (fclose(f) != 0) {
        perror(path);
        return 1;
    }
    printf("%s: 0x%08lX (code.bin +0x%06lX), %u bytes\n", path, address, offset, len);
    return 0;
}

#ifdef _WIN32
#include <direct.h>
#define MKDIR(p) _mkdir(p)
#else
#include <sys/stat.h>
#define MKDIR(p) mkdir(p, 0755)
#endif

int main(void)
{
    int err = 0;
    MKDIR("out");
    MKDIR("out/000400000011C500");
    MKDIR("out/000400000011C400");
    err |= write_ips("out/000400000011C500/code.ips", ORAS_KISSHINY_AS, kReturnTrue, sizeof kReturnTrue);
#ifdef ORAS_KISSHINY_OR
    err |= write_ips("out/000400000011C400/code.ips", ORAS_KISSHINY_OR, kReturnTrue, sizeof kReturnTrue);
#else
    puts("no Omega Ruby address for kIsShiny: OR patch not written");
#endif
    return err;
}
