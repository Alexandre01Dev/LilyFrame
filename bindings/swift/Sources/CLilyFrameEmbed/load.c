#include "CLilyFrameEmbed.h"

#include <dlfcn.h>

const char *lilyframe_load(const char *path, lilyframe_functions *functions, uint32_t *abi) {
    void *library = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!library) return dlerror();
    __typeof__(lfe_abi_version) *version = dlsym(library, "lfe_abi_version");
    if (!version) return dlerror();
    *abi = version();
    if (*abi != LFE_ABI_VERSION) return NULL;
#define LILYFRAME_FIND(name) \
    if (!(functions->name = dlsym(library, "lfe_" #name))) return dlerror();
    LILYFRAME_FUNCTIONS(LILYFRAME_FIND)
    return NULL;
}
