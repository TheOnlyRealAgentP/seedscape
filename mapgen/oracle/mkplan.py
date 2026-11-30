import random
random.seed(7)
NEWEST = 28; MC118 = 22  # cubiomes enum: MC_1_18 == 22 per site data
seeds = [0, 1, -1, 6666, 123456789012345, -987654321987, 4294972605]
def lohi(s):
    u = s & 0xFFFFFFFFFFFFFFFF
    return u & 0xFFFFFFFF, u >> 32
out = []
def P(*a): out.append(' '.join(str(x) for x in a))
for mc in range(1, NEWEST + 1):
    P('mcname', mc)
    for sid in (0, 1, 3, 6666) if mc in (1, 8, 15, 22, 28) else (6666,):
        pass
    for s in seeds[: (7 if mc in (1, 3, 8, 12, 15, 17, 18, 20, 22, 24, 26, 27, 28) else 3)]:
        lo, hi = lohi(s)
        for dim in (0, -1, 1):
            for large in ((0, 1) if dim == 0 and mc >= 4 else (0,)):
                P('init', mc, lo, hi, dim, large, 0)
                P('biomes', -300, 200, 48, 48, 4, 16)
                P('biomes', 37, -51, 32, 32, 16, 4)
                P('biomes', -9, 13, 16, 16, 64, 1)
                P('biomes', 2, -3, 8, 8, 256, 0)
                if mc < MC118 or s in (6666, 1):
                    P('biomes', 1000, -2000, 24, 24, 1, 63)
                for i in range(4):
                    P('biomeat', 4, random.randint(-5000, 5000), random.randint(-10, 60), random.randint(-5000, 5000))
                if large: continue
                for st in range(0, 25):
                    P('info', st)
                    P('structs', st, -3, -3, 3, 3, 1)
                    if st in (1, 5, 6, 7, 11, 13, 18, 19, 20, 23, 24):
                        P('structs', st, -6, 2, -1, 5, 0)
                if dim == 0:
                    P('heights', -64, 96, 24, 24)
                    P('sparse', 400, -300, 8, 6, 6)
                    P('strongholds', 12 if s in (6666, 0) else 3)
                    P('spawn', 0)
                    if mc < MC118 or s == 6666: P('spawn', 1)
                    P('slime', -20, -20, 40, 40)
                if dim == 1:
                    P('gateways')
                for i in range(3):
                    P('viable', random.choice([1,5,6,7,8,9,10,11,13,18,19,20,23,24]), random.randint(-3000, 3000) & ~15, random.randint(-3000, 3000) & ~15)
    # bedrock
    if mc >= MC118:
        for s in (6666, 4294972605, -5):
            lo, hi = lohi(s)
            for dim in (0, -1, 1):
                P('init', mc, lo, hi, dim, 0, 1)
                for st in range(0, 25):
                    P('structs', st, -3, -3, 3, 3, 1)
                P('biomeat', 4, 100, 16, -200)
    for st in range(0, 25):
        P('avail', st, mc, 0); P('avail', st, mc, 1)
for mc in (1, 3, 8, 15, 22, 28):
    for i in range(0, 256): P('name', mc, i); P('bdim', mc, i)
for i in range(256): P('color', i)
# seed-only queries
for k in range(200):
    s = random.randint(-2**63, 2**63 - 1); lo, hi = lohi(s)
    P('init', random.choice([15, 22, 28]), 0, 0, 0, 0, random.randint(0, 1))
    P('pos', random.choice([1, 5, 6, 7, 8, 9, 10, 11, 13, 14, 23, 24]), lo, hi, random.randint(-50, 50), random.randint(-50, 50))
    P('shapprox', lo, hi)
# seed-finder path: reseed then structures/biomes
P('init', 28, 0, 0, 0, 0, 0)
for k in range(40):
    s = random.randint(-2**40, 2**40); lo, hi = lohi(s)
    P('reseed', lo, hi, k & 1)
    P('structs', 5, -2, -2, 2, 2, 1)
    P('biomeat', 4, random.randint(-500, 500), 16, random.randint(-500, 500))
open('plan.txt', 'w').write('\n'.join(out) + '\n')
print(len(out), 'ops')
