/* LilyFrame's HTML/CSS compiler in Rust (native/lilyframe-compiler), C ABI version 2.
 *
 * A static site's page compiled as LilyFrameDesktop compiles it: its node records are the page bundle's NODE section
 * body (bundle format 7: the count, then each node in pre-order with its parent's place, -1 for the root, and its
 * properties, the first the core's style record), the page in its window (a #viewport box around the html element).
 * Version 2 adds its states: the STAT section body (each distinct delta, then per node the delta hovering, pressing,
 * focusing it from the keyboard and otherwise, -1 for none) and the MDIA section body (each window width range with
 * its delta in a zlib stream), as LilyBundle writes them.
 */
#ifndef LILYFRAME_COMPILER_H
#define LILYFRAME_COMPILER_H

#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFC_ABI_VERSION 2u

typedef struct LfcPage LfcPage;

/* Which byte string lfc_page_bytes reads. */
#define LFC_NODES 0u       /* the NODE section body */
#define LFC_UNSUPPORTED 1u /* what the compiler approximated or refused, UTF-8 lines joined by '\n' */
#define LFC_WARNINGS 2u    /* what the browser drops (invalid CSS) */
#define LFC_NOT_DRAWN 3u   /* paint the host does not draw */
#define LFC_STATES 4u      /* the STAT section body (made with the page: a state or a width the core cannot show
                              past its depth makes the page not compiled) */
#define LFC_MEDIA 5u       /* the MDIA section body */

uint32_t lfc_abi_version(void);

/* page: relative to folder, NULL for index.html; width and height in CSS pixels. NULL when the page cannot be read. */
LfcPage *lfc_compile_site(const char *folder, const char *page, double width, double height);
bool lfc_page_compiled(const LfcPage *page);
/* Valid until the page is freed. */
const uint8_t *lfc_page_bytes(const LfcPage *page, uint32_t kind, size_t *length);
void lfc_page_free(LfcPage *page);

#ifdef __cplusplus
}
#endif

#endif
