// Oracle: runs a plan of seedmap calls against the real cubiomes and prints hashes.
#define main seedmap_unused_main
#define EXPORT(name)
#include "seedmap.c"
#undef main
#include <stdio.h>
#include <string.h>
static unsigned long long fnv_i(const int *a, int n) { unsigned long long h = 1469598103934665603ULL; for (int i = 0; i < n; i++) { unsigned v = (unsigned)a[i]; for (int k = 0; k < 4; k++) { h ^= (v >> (8*k)) & 255; h *= 1099511628211ULL; } } return h; }
static unsigned long long fnv_f(const float *a, int n) { unsigned long long h = 1469598103934665603ULL; for (int i = 0; i < n; i++) { int v = (int)(a[i] * 1000.0f); for (int k = 0; k < 4; k++) { h ^= ((unsigned)v >> (8*k)) & 255; h *= 1099511628211ULL; } } return h; }
int main(int argc, char **argv) {
    int verbose = argc > 1;
    char op[32]; long long a[8];
    while (scanf("%31s", op) == 1) {
        int na = 0; int c;
        while ((c = getchar()) != '\n' && c != EOF) { ungetc(c, stdin); if (scanf("%lld", &a[na]) == 1) na++; else { getchar(); } }
        int r = 0, n = 0, nf = 0;
        if (!strcmp(op, "init")) r = ss_init(a[0], (uint32_t)a[1], (uint32_t)a[2], a[3], a[4], a[5]);
        else if (!strcmp(op, "biomes")) { r = ss_biomes(a[0], a[1], a[2], a[3], a[4], a[5]); n = r == 0 ? a[2]*a[3] : 0; }
        else if (!strcmp(op, "heights")) { r = ss_heights(a[0], a[1], a[2], a[3]); n = nf = a[2]*a[3]; }
        else if (!strcmp(op, "sparse")) { r = ss_heights_sparse(a[0], a[1], a[2], a[3], a[4]); n = nf = a[3]*a[4]; }
        else if (!strcmp(op, "info")) { r = ss_struct_info(a[0]); n = 1; }
        else if (!strcmp(op, "structs")) { r = ss_structs(a[0], a[1], a[2], a[3], a[4], a[5]); n = r > 0 ? r*3 : 0; }
        else if (!strcmp(op, "strongholds")) { r = ss_strongholds(a[0]); n = r > 0 ? r*2 : 0; }
        else if (!strcmp(op, "spawn")) { r = ss_spawn(a[0]); n = 2; }
        else if (!strcmp(op, "slime")) { r = ss_slime(a[0], a[1], a[2], a[3]); n = a[2]*a[3]; }
        else if (!strcmp(op, "gateways")) { r = ss_end_gateways(); n = r*2; }
        else if (!strcmp(op, "biomeat")) { r = ss_biome_at(a[0], a[1], a[2], a[3]); }
        else if (!strcmp(op, "avail")) { r = ss_struct_avail(a[0], a[1], a[2]); n = r ? 1 : 0; }
        else if (!strcmp(op, "viable")) { r = ss_viable(a[0], a[1], a[2]); }
        else if (!strcmp(op, "pos")) { r = ss_struct_pos(a[0], (uint32_t)a[1], (uint32_t)a[2], a[3], a[4]); n = r ? 2 : 0; }
        else if (!strcmp(op, "shapprox")) { r = ss_stronghold_approx((uint32_t)a[0], (uint32_t)a[1]); n = 2; }
        else if (!strcmp(op, "name")) { const char *s = ss_biome_name(a[0], a[1]); printf("name %lld %lld %s\n", a[0], a[1], s ? s : "(null)"); continue; }
        else if (!strcmp(op, "mcname")) { const char *s = ss_mc_name(a[0]); printf("mcname %lld %s\n", a[0], s ? s : "(null)"); continue; }
        else if (!strcmp(op, "color")) { r = ss_biome_color(a[0]); }
        else if (!strcmp(op, "bdim")) { r = ss_biome_dim(a[0], a[1]); }
        else if (!strcmp(op, "reseed")) { r = ss_reseed((uint32_t)a[0], (uint32_t)a[1], a[2]); }
        else if (!strcmp(op, "edition")) { r = ss_set_edition(a[0]); }
        printf("%s", op); for (int i = 0; i < na; i++) printf(" %lld", a[i]);
        printf(" -> %d", r);
        if (n) printf(" i%016llx", fnv_i(out_buf, n));
        if (nf) printf(" f%016llx", fnv_f(out_f, nf));
        if (verbose && n) { printf(" ["); for (int i = 0; i < n && i < 64; i++) printf("%d ", out_buf[i]); printf("]"); }
        printf("\n");
    }
    return 0;
}
