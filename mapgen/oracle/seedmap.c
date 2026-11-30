// Reference: the old C wrapper around cubiomes (formerly wasm/seedmap.c). Only built by the oracle now.
// One generator per Web Worker; all results are written to a shared static buffer.
#include "../../cubiomes/generator.h"
#include "../../cubiomes/finders.h"
#include "../../cubiomes/util.h"
#include <stdlib.h>
#include <string.h>

#ifndef EXPORT
#define EXPORT(name) __attribute__((export_name(#name)))
#endif

static Generator g;
static SurfaceNoise sn;
static int g_mc = MC_NEWEST, g_dim = 0, g_ready = 0, g_large = 0;
static uint64_t g_seed = 0;
static int g_bedrock = 0;

//==============================================================================
// Bedrock Edition structure placement (own implementation).
// Facts used (cross-checked across SeedFinder, MCBE-seedcracker, mc-mapper):
//  region seed = (uint32)(rx*341873128712 + rz*132897987541 + seed + salt)
//  RNG = MT19937; uniform spread: x=next%range, z=next%range;
//  triangular spread: x=(n0%r+n1%r)/2, z=(n2%r+n3%r)/2; block = (reg*spacing+off)*16+8
//==============================================================================
static uint32_t mt_out[8];
static void mt_first(uint32_t seed, int n)   // first n (<=8) tempered MT19937 outputs
{
    uint32_t a[8 + 397 + 1];
    int k = n + 397;
    a[0] = seed;
    for (int i = 1; i <= k; i++) a[i] = 1812433253U * (a[i-1] ^ (a[i-1] >> 30)) + (uint32_t)i;
    for (int i = 0; i < n; i++) {
        uint32_t y = (a[i] & 0x80000000U) | (a[i+1] & 0x7fffffffU);
        uint32_t v = a[i+397] ^ (y >> 1) ^ ((y & 1U) ? 0x9908b0dfU : 0U);
        v ^= v >> 11; v ^= (v << 7) & 0x9d2c5680U; v ^= (v << 15) & 0xefc60000U; v ^= v >> 18;
        mt_out[i] = v;
    }
}

enum { SPREAD_UNIFORM, SPREAD_TRIANGULAR, SPREAD_JAVA };
typedef struct { int32_t salt; int spacing, range, spread, dim; } BConf;

static int bedrock_conf(int stype, int mc, BConf *c)
{
    int m18 = mc >= MC_1_18;
    switch (stype) {
    case Village:        *c = m18 ? (BConf){10387312,34,26,SPREAD_TRIANGULAR,0} : (BConf){10387312,27,17,SPREAD_TRIANGULAR,0}; return 1;
    case Shipwreck:      *c = m18 ? (BConf){165745295,24,20,SPREAD_UNIFORM,0} : (BConf){165745295,10,5,SPREAD_TRIANGULAR,0}; return 1;
    case Ocean_Ruin:     *c = m18 ? (BConf){14357621,20,12,SPREAD_UNIFORM,0} : (BConf){14357621,12,5,SPREAD_TRIANGULAR,0}; return 1;
    case Desert_Pyramid: case Jungle_Pyramid: case Swamp_Hut: case Igloo:
                         *c = (BConf){14357617,32,24,SPREAD_UNIFORM,0}; return 1;
    case Ruined_Portal:  *c = (BConf){40552231,40,25,SPREAD_UNIFORM,0}; return 1;
    case Outpost:        *c = (BConf){165745296,80,56,SPREAD_TRIANGULAR,0}; return 1;
    case Mansion:        *c = (BConf){10387319,80,60,SPREAD_TRIANGULAR,0}; return 1;
    case Monument:       *c = (BConf){10387313,32,27,SPREAD_TRIANGULAR,0}; return 1;
    case Treasure:       *c = (BConf){16842397,4,2,SPREAD_TRIANGULAR,0}; return 1;
    case Ancient_City:   *c = (BConf){20083232,24,16,SPREAD_TRIANGULAR,0}; return mc >= MC_1_19_2;
    case Fortress: case Bastion:
                         *c = (BConf){30084232,30,26,SPREAD_UNIFORM,DIM_NETHER}; return mc >= MC_1_16_1;
    case Ruined_Portal_N:*c = (BConf){40552231,25,15,SPREAD_UNIFORM,DIM_NETHER}; return 1;
    case End_City:       *c = (BConf){10387313,20,9,SPREAD_TRIANGULAR,DIM_END}; return 1;
    case Trail_Ruins:    *c = (BConf){83469867,34,26,SPREAD_JAVA,0}; return mc >= MC_1_20;
    case Trial_Chambers: *c = (BConf){94251327,34,22,SPREAD_JAVA,0}; return mc >= MC_1_21_1;
    default: return 0;
    }
}

static int bedrock_pos(int stype, int mc, uint64_t seed, int rx, int rz, Pos *p)
{
    BConf c;
    if (!bedrock_conf(stype, mc, &c)) return 0;
    if (c.spread == SPREAD_JAVA) return getStructurePos(stype, mc, seed, rx, rz, p);
    uint64_t rs = (uint64_t)(int64_t)rx * 341873128712ULL + (uint64_t)(int64_t)rz * 132897987541ULL
                + seed + (uint64_t)(int64_t)c.salt;
    int nether_complex = (stype == Fortress || stype == Bastion);
    int ox, oz;
    if (c.spread == SPREAD_UNIFORM) {
        mt_first((uint32_t)rs, nether_complex ? 3 : 2);
        ox = mt_out[0] % c.range; oz = mt_out[1] % c.range;
        // Fortress vs bastion: third roll, 0-1 fortress, 2-5 bastion (inferred, not verified in-game)
        if (nether_complex && ((mt_out[2] % 6) >= 2) != (stype == Bastion)) return 0;
    } else {
        mt_first((uint32_t)rs, 4);
        ox = ((int)(mt_out[0] % c.range) + (int)(mt_out[1] % c.range)) / 2;
        oz = ((int)(mt_out[2] % c.range) + (int)(mt_out[3] % c.range)) / 2;
    }
    p->x = (int)(((int64_t)rx * c.spacing + ox) * 16 + 8);
    p->z = (int)(((int64_t)rz * c.spacing + oz) * 16 + 8);
    if (stype == End_City && (int64_t)p->x * p->x + (int64_t)p->z * p->z < 1008LL * 1008LL) return 0;
    return 1;
}

// Edition dispatch
static int struct_cfg(int stype, int *regionSize, int *dim)
{
    if (g_bedrock) {
        BConf c; if (!bedrock_conf(stype, g_mc, &c)) return 0;
        *regionSize = c.spacing; *dim = c.dim; return 1;
    }
    StructureConfig sc;
    if (!getStructureConfig(stype, g_mc, &sc)) return 0;
    *regionSize = sc.regionSize; *dim = sc.dim; return 1;
}
static int struct_pos(int stype, uint64_t seed, int rx, int rz, Pos *p)
{
    return g_bedrock ? bedrock_pos(stype, g_mc, seed, rx, rz, p)
                     : getStructurePos(stype, g_mc, seed, rx, rz, p);
}

// Generic output buffer (ints / floats), 4M entries = 16 MB
#define OUT_CAP (1 << 22)
static int out_buf[OUT_CAP];
static float out_f[OUT_CAP];

EXPORT(ss_out_ptr) int *ss_out_ptr(void) { return out_buf; }
EXPORT(ss_outf_ptr) float *ss_outf_ptr(void) { return out_f; }
EXPORT(ss_out_cap) int ss_out_cap(void) { return OUT_CAP; }
EXPORT(ss_newest) int ss_newest(void) { return MC_NEWEST; }

EXPORT(ss_init)
int ss_init(int mc, uint32_t seedLo, uint32_t seedHi, int dim, int largeBiomes, int bedrock)
{
    g_mc = mc; g_dim = dim; g_large = largeBiomes; g_bedrock = bedrock;
    g_seed = ((uint64_t)seedHi << 32) | seedLo;
    // Bedrock Nether/End generators use only the low 32 bits, sign-extended (unverified)
    uint64_t gen_seed = (bedrock && dim != DIM_OVERWORLD) ? (uint64_t)(int64_t)(int32_t)seedLo : g_seed;
    setupGenerator(&g, mc, largeBiomes ? LARGE_BIOMES : 0);
    applySeed(&g, dim, gen_seed);
    initSurfaceNoise(&sn, dim, gen_seed);
    g_ready = 1;
    return 0;
}

// Biomes for a w*h area at the given scale (1,4,16,64,256) at height y (in scaled units)
EXPORT(ss_biomes)
int ss_biomes(int x, int z, int w, int h, int scale, int y)
{
    if (!g_ready) return -1;
    Range r = {scale, x, z, w, h, y, 1};
    size_t need = getMinCacheSize(&g, scale, w, 1, h);
    if (need > OUT_CAP) return -2;
    return genBiomes(&g, out_buf, r);
}

// Approximate surface heights at 1:4 scale into out_f, biome ids into out_buf
EXPORT(ss_heights)
int ss_heights(int x, int z, int w, int h)
{
    if (!g_ready) return -1;
    if ((size_t)w * h > OUT_CAP) return -2;
    return mapApproxHeight(out_f, out_buf, &g, &sn, x, z, w, h);
}

// Structure config: returns regionSize in chunks (0 if unavailable). dim -> out_buf[0]
EXPORT(ss_struct_info)
int ss_struct_info(int stype)
{
    int rs, dim;
    if (!struct_cfg(stype, &rs, &dim)) return 0;
    out_buf[0] = dim;
    return rs;
}

// Bedrock checks the biome in the structure's own cell (sets agree across sources)
static int bedrock_own_biome_ok(int stype, int bx, int bz)
{
    int yq = (g_dim == DIM_OVERWORLD && g_mc >= MC_1_18) ? (320 >> 2) : (63 >> 2);
    int bio = getBiomeAt(&g, 4, bx >> 2, yq, bz >> 2);
    if (bio < 0) return 0;
    switch (stype) {
    case Village:
        return bio == plains || bio == sunflower_plains || bio == desert || bio == savanna ||
               bio == taiga || bio == snowy_tundra || bio == snowy_taiga || bio == meadow;
    case Shipwreck:  return bio == beach || bio == snowy_beach || isOceanic(bio);
    case Ocean_Ruin: return isOceanic(bio);
    case Monument:   return isDeepOcean(bio);
    case Bastion:    return bio != basalt_deltas;
    default:         return 1;
    }
}

static int viable(int stype, int bx, int bz)
{
    if (g_bedrock) {
        if (stype == Fortress || stype == Ruined_Portal_N) return 1;
        // Bastion and Village: Bedrock own-cell biome list decides alone (Bedrock has snowy-taiga
        // villages that Java lacks; verified vs seed 6666 in-game list + Chunkbase seed 4294972605)
        if (stype == Bastion || stype == Village) return bedrock_own_biome_ok(stype, bx, bz);
        if (!isViableStructurePos(stype, &g, bx, bz, 0)) return 0;
        if (g_dim != DIM_OVERWORLD || stype == Trail_Ruins || stype == Trial_Chambers) return 1;
        return bedrock_own_biome_ok(stype, bx, bz);
    }
    if (stype == End_City) {
        if (!isViableStructurePos(stype, &g, bx, bz, 0)) return 0;
        return isViableEndCityTerrain(&g, &sn, bx, bz);
    }
    if (!isViableStructurePos(stype, &g, bx, bz, 0)) return 0;
    if (g_mc >= MC_1_18 && g_dim == DIM_OVERWORLD) {
        if (!isViableStructureTerrain(stype, &g, bx, bz)) return 0;
    }
    return 1;
}

// Structures of a type in region rect [rx0..rx1] x [rz0..rz1].
// Writes (x, z, extra) triples to out_buf; returns count.
EXPORT(ss_structs)
int ss_structs(int stype, int rx0, int rz0, int rx1, int rz1, int check)
{
    if (!g_ready) return -1;
    int rs, sdim;
    if (!struct_cfg(stype, &rs, &sdim)) return 0;
    if (sdim != g_dim) return 0;
    int n = 0;
    for (int rz = rz0; rz <= rz1; rz++) {
        for (int rx = rx0; rx <= rx1; rx++) {
            Pos p;
            if (!struct_pos(stype, g_seed, rx, rz, &p)) continue;
            if (check && !viable(stype, p.x, p.z)) continue;
            int extra = 0;
            if (stype == Village && !g_bedrock) {
                StructureVariant sv;
                memset(&sv, 0, sizeof sv);
                int bid = getBiomeAt(&g, 4, (p.x >> 2) + 2, 16, (p.z >> 2) + 2);
                if (getVariant(&sv, stype, g_mc, g_seed, p.x, p.z, bid)) {
                    extra = sv.abandoned;
                }
            }
            if (n * 3 + 3 > OUT_CAP) return n;
            out_buf[n*3] = p.x; out_buf[n*3+1] = p.z; out_buf[n*3+2] = extra;
            n++;
        }
    }
    return n;
}

static Generator og_buf;
static Generator *overworld_gen(void)
{
    if (g_dim == DIM_OVERWORLD) return &g;
    setupGenerator(&og_buf, g_mc, g_large ? LARGE_BIOMES : 0);
    applySeed(&og_buf, DIM_OVERWORLD, g_seed);
    return &og_buf;
}

// Strongholds (overworld). Writes (x,z) pairs; returns count.
EXPORT(ss_strongholds)
int ss_strongholds(int maxn)
{
    if (!g_ready) return -1;
    Generator *og = overworld_gen();
    StrongholdIter sh;
    initFirstStronghold(&sh, g_mc, g_seed);
    int n = 0;
    while (n < maxn) {
        int more = nextStronghold(&sh, og);
        out_buf[n*2] = sh.pos.x; out_buf[n*2+1] = sh.pos.z;
        n++;
        if (more <= 0) break;
    }
    return n;
}

// World spawn (overworld). accurate=0 uses fast estimate.
EXPORT(ss_spawn)
int ss_spawn(int accurate)
{
    if (!g_ready) return -1;
    Generator *og = overworld_gen();
    Pos p;
    if (accurate) p = getSpawn(og);
    else { uint64_t rng; p = estimateSpawn(og, &rng); }
    out_buf[0] = p.x; out_buf[1] = p.z;
    return 0;
}

// Slime chunks in chunk rect; writes a 0/1 grid into out_buf
EXPORT(ss_slime)
int ss_slime(int cx, int cz, int w, int h)
{
    if ((size_t)w * h > OUT_CAP) return -2;
    for (int j = 0; j < h; j++)
        for (int i = 0; i < w; i++)
            out_buf[j*w+i] = isSlimeChunk(g_seed, cx + i, cz + j);
    return 0;
}

// Fixed End gateway ring (20 positions as x,z pairs)
EXPORT(ss_end_gateways)
int ss_end_gateways(void)
{
    if (g_mc < MC_1_9) return 0;
    Pos src[20];
    getFixedEndGateways(g_mc, g_seed, src);
    for (int i = 0; i < 20; i++) { out_buf[i*2] = src[i].x; out_buf[i*2+1] = src[i].z; }
    return 20;
}

// Biome metadata: writes name into a char buffer; color triple into out_buf
static char name_buf[128];
static unsigned char colors[256][3];
static int colors_ready = 0;
EXPORT(ss_biome_name)
const char *ss_biome_name(int mc, int id)
{
    const char *s = biome2str(mc, id);
    if (!s) return 0;
    strncpy(name_buf, s, sizeof name_buf - 1);
    name_buf[sizeof name_buf - 1] = 0;
    return name_buf;
}
EXPORT(ss_biome_color)
int ss_biome_color(int id)
{
    if (!colors_ready) { initBiomeColors(colors); colors_ready = 1; }
    if (id < 0 || id > 255) return 0;
    return (colors[id][0] << 16) | (colors[id][1] << 8) | colors[id][2];
}
EXPORT(ss_mc_name)
const char *ss_mc_name(int mc) { return mc2str(mc); }

// Reseed without re-running setup (fast path for seed searching)
EXPORT(ss_set_edition)
int ss_set_edition(int bedrock) { g_bedrock = bedrock; return 0; }

EXPORT(ss_reseed)
int ss_reseed(uint32_t seedLo, uint32_t seedHi, int withSurface)
{
    g_seed = ((uint64_t)seedHi << 32) | seedLo;
    applySeed(&g, g_dim, g_seed);
    if (withSurface) initSurfaceNoise(&sn, g_dim, g_seed);
    return 0;
}

EXPORT(ss_biome_at)
int ss_biome_at(int scale, int x, int y, int z)
{
    return getBiomeAt(&g, scale, x, y, z);
}

// Sparse heights: grid of w*h points spaced 'step' (in 1:4 units) from (x,z) in 1:4 units.
EXPORT(ss_heights_sparse)
int ss_heights_sparse(int x, int z, int step, int w, int h)
{
    if (!g_ready) return -1;
    if ((size_t)w * h > OUT_CAP) return -2;
    if (step <= 1) return ss_heights(x, z, w, h);
    float y; int id;
    for (int j = 0; j < h; j++)
        for (int i = 0; i < w; i++) {
            if (mapApproxHeight(&y, &id, &g, &sn, x + i*step, z + j*step, 1, 1) != 0) {
                y = 0; id = -1;
            }
            out_f[j*w+i] = y; out_buf[j*w+i] = id;
        }
    return 0;
}

// Biome dimension for a version: 0/-1/1 if it generates, 1000 otherwise
EXPORT(ss_biome_dim)
int ss_biome_dim(int mc, int id)
{
    if (!biomeExists(mc, id)) return 1000;
    int d = getDimension(id);
    if (d == DIM_OVERWORLD && !isOverworld(mc, id)) return 1000;
    return d;
}

// Seed-only structure position (no generator needed). Returns 1 and writes x,z to out_buf.
EXPORT(ss_struct_pos)
int ss_struct_pos(int stype, uint32_t seedLo, uint32_t seedHi, int rx, int rz)
{
    uint64_t s = ((uint64_t)seedHi << 32) | seedLo;
    Pos p;
    if (!struct_pos(stype, s, rx, rz, &p)) return 0;
    out_buf[0] = p.x; out_buf[1] = p.z;
    return 1;
}
// Biome/terrain viability using the currently seeded generator.
EXPORT(ss_viable)
int ss_viable(int stype, int bx, int bz) { return viable(stype, bx, bz); }

// First stronghold approximate position from seed only (writes x,z)
EXPORT(ss_stronghold_approx)
int ss_stronghold_approx(uint32_t seedLo, uint32_t seedHi)
{
    uint64_t s = ((uint64_t)seedHi << 32) | seedLo;
    StrongholdIter sh;
    Pos p = initFirstStronghold(&sh, g_mc, s);
    out_buf[0] = p.x; out_buf[1] = p.z;
    return 0;
}

// Is structure type available for (mc, edition)? returns regionSize or 0; dim in out_buf[0]
EXPORT(ss_struct_avail)
int ss_struct_avail(int stype, int mc, int bedrock)
{
    int save_mc = g_mc, save_b = g_bedrock, rs = 0, dim = 0;
    g_mc = mc; g_bedrock = bedrock;
    if (struct_cfg(stype, &rs, &dim)) out_buf[0] = dim; else rs = 0;
    g_mc = save_mc; g_bedrock = save_b;
    return rs;
}
