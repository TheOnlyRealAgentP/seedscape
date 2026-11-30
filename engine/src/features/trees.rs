//! The game's tree feature: trunk placers, foliage placers, root placer, decorators; and
//! fallen trees.
use super::*;

#[derive(Clone, Copy)]
struct Att {
    pos: P,
    radius: i32,
    double: bool,
}

struct T<'a> {
    cf: &'a Value,
    logs: Vec<P>,
    leaves: Vec<P>,
    leafset: HashSet<P>,
    roots: Vec<P>,
    grow_through: Option<&'a Value>,
}

fn gi(v: &Value, k: &str, d: i32) -> i32 {
    v.get(k).and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(d)
}
fn sample<'a>(g: &mut Gen<'a>, v: &Value, k: &str, d: i32) -> i32 {
    match v.get(k) {
        Some(x) => g.int(x),
        None => d,
    }
}

fn valid_tree_pos(g: &mut Gen, p: P) -> bool {
    let b = g.get(p);
    g.flags_of(b) & 1 != 0 || g.tag(b, "replaceable_by_trees")
}
fn is_free(g: &mut Gen, p: P) -> bool {
    valid_tree_pos(g, p) || { let b = g.get(p); g.flags_of(b) & 64 != 0 }
}
fn air_or_leaves(g: &mut Gen, p: P) -> bool {
    g.flags_at(p) & 33 != 0
}

impl<'a> T<'a> {
    fn log(&mut self, g: &mut Gen<'a>, p: P, axis: Option<&str>) -> bool {
        let ok = valid_tree_pos(g, p) || match self.grow_through {
            Some(c) => {
                let b = g.get(p);
                match c.as_str() {
                    Some(s) if s.starts_with('#') => g.tag(b, s),
                    _ => list_of(Some(c)).iter().any(|x| x.as_str().map(|s| crate::blocks::ns(s) == g.reg.name(b)).unwrap_or(false)),
                }
            }
            None => false,
        };
        if !ok {
            return false;
        }
        let tp = self.cf.get("trunk_provider").unwrap_or(&Value::Null);
        if let Some(mut s) = g.provide(tp, p) {
            if let Some(a) = axis {
                if g.prop(s, "axis").is_some() {
                    s = g.with(s, "axis", a);
                }
            }
            self.logs.push(p);
            g.set(p, s);
        }
        true
    }
    fn log_if_free(&mut self, g: &mut Gen<'a>, p: P) {
        if is_free(g, p) {
            self.log(g, p, None);
        }
    }
    fn dirt(&mut self, g: &mut Gen<'a>, p: P) {
        let v = self.cf.get("below_trunk_provider").or(self.cf.get("dirt_provider"));
        if let Some(v) = v {
            if let Some(s) = g.provide(v, p) {
                g.set(p, s);
            }
        }
    }
    fn leaf(&mut self, g: &mut Gen<'a>, p: P) -> bool {
        let b = g.get(p);
        if g.prop(b, "persistent") == Some("true") || !valid_tree_pos(g, p) {
            return false;
        }
        let fp = self.cf.get("foliage_provider").unwrap_or(&Value::Null);
        let water = g.flags_of(b) & 2 != 0 && g.name(b) == "water";
        if let Some(mut s) = g.provide(fp, p) {
            if g.prop(s, "waterlogged").is_some() {
                s = g.with(s, "waterlogged", if water { "true" } else { "false" });
            }
            if self.leafset.insert(p) {
                self.leaves.push(p);
            }
            g.set(p, s);
        }
        true
    }
}

fn size_at(ms: &Value, height: i32, y: i32) -> i32 {
    match typ(ms) {
        "three_layers_feature_size" => {
            let (limit, ul) = (gi(ms, "limit", 1), gi(ms, "upper_limit", 1));
            if y < limit {
                gi(ms, "lower_size", 0)
            } else if y >= height - ul {
                gi(ms, "upper_size", 1)
            } else {
                gi(ms, "middle_size", 1)
            }
        }
        _ => {
            if y < gi(ms, "limit", 1) { gi(ms, "lower_size", 0) } else { gi(ms, "upper_size", 1) }
        }
    }
}

pub fn tree<'a>(g: &mut Gen<'a>, cf: &'a Value, origin: P) -> bool {
    let (tp, fp) = match (cf.get("trunk_placer"), cf.get("foliage_placer")) { (Some(a), Some(b)) => (a, b), _ => return false };
    let height = gi(tp, "base_height", 4) + g.r.int(gi(tp, "height_rand_a", 0) + 1) + g.r.int(gi(tp, "height_rand_b", 0) + 1);
    let fheight = match typ(fp) {
        "spruce_foliage_placer" => (height - sample(g, fp, "trunk_height", 0)).max(4),
        "mega_pine_foliage_placer" => sample(g, fp, "crown_height", 1),
        "acacia_foliage_placer" => 0,
        "dark_oak_foliage_placer" => 4,
        "random_spread_foliage_placer" => sample(g, fp, "foliage_height", 1),
        _ => sample(g, fp, "height", 0),
    };
    let k = height - fheight;
    let mut fradius = sample(g, fp, "radius", 0);
    if typ(fp) == "pine_foliage_placer" {
        fradius += g.r.int((k + 1).max(1));
    }
    let rp = cf.get("root_placer");
    let trunk_origin = match rp {
        Some(r) => up(origin, sample(g, r, "trunk_offset_y", 0)),
        None => origin,
    };
    let lo = origin[1].min(trunk_origin[1]);
    let hi = origin[1].max(trunk_origin[1]) + height + 1;
    if lo < g.min_y + 1 || hi > g.max_y {
        return false;
    }
    let ms = cf.get("minimum_size").unwrap_or(&Value::Null);
    let ignore_vines = cf.get("ignore_vines").and_then(|x| x.as_bool()).unwrap_or(false);
    // the tallest trunk that fits
    let mut free = height;
    'outer: for i in 0..=height + 1 {
        let j = size_at(ms, height, i);
        for dx in -j..=j {
            for dz in -j..=j {
                let q = [trunk_origin[0] + dx, trunk_origin[1] + i, trunk_origin[2] + dz];
                if !is_free(g, q) || (!ignore_vines && g.name_at(q) == "vine") {
                    free = i - 2;
                    break 'outer;
                }
            }
        }
    }
    let clipped = ms.get("min_clipped_height").and_then(|x| x.as_i64()).map(|x| x as i32);
    if !(free >= height || clipped.map(|c| free >= c).unwrap_or(false)) {
        return false;
    }
    let mut t = T { cf, logs: vec![], leaves: vec![], leafset: HashSet::new(), roots: vec![], grow_through: tp.get("can_grow_through") };
    if let Some(r) = rp {
        if !mangrove_roots(g, &mut t, r, origin, trunk_origin) {
            return false;
        }
    }
    let atts = trunk(g, &mut t, tp, free, trunk_origin);
    for a in atts {
        foliage(g, &mut t, fp, free, a, fheight, fradius);
    }
    if t.logs.is_empty() && t.leaves.is_empty() {
        return false;
    }
    if let Some(decs) = cf.get("decorators").and_then(|x| x.as_array()) {
        if !decs.is_empty() {
            let mut logs = java_set_order(&t.logs);
            logs.sort_by_key(|p| p[1]);
            let mut leaves = java_set_order(&t.leaves);
            leaves.sort_by_key(|p| p[1]);
            let mut roots = java_set_order(&t.roots);
            roots.sort_by_key(|p| p[1]);
            for dv in decs {
                decorate(g, dv, &logs, &leaves, &roots);
            }
        }
    }
    true
}

fn trunk<'a>(g: &mut Gen<'a>, t: &mut T<'a>, tp: &'a Value, h: i32, p: P) -> Vec<Att> {
    let att = |pos: P, radius: i32, double: bool| Att { pos, radius, double };
    match typ(tp) {
        "forking_trunk_placer" => {
            t.dirt(g, up(p, -1));
            let mut list = vec![];
            let dir = g.r.horizontal();
            let i = h - g.r.int(4) - 1;
            let mut j = 3 - g.r.int(3);
            let (mut x, mut z) = (p[0], p[2]);
            let mut top = None;
            for i1 in 0..h {
                let y = p[1] + i1;
                if i1 >= i && j > 0 {
                    x += dir[0];
                    z += dir[2];
                    j -= 1;
                }
                if t.log(g, [x, y, z], None) {
                    top = Some(y + 1);
                }
            }
            if let Some(y) = top {
                list.push(att([x, y, z], 1, false));
            }
            x = p[0];
            z = p[2];
            let dir1 = g.r.horizontal();
            if dir1 != dir {
                let k2 = i - g.r.int(2) - 1;
                let mut k1 = 1 + g.r.int(3);
                top = None;
                let mut l1 = k2;
                while l1 < h && k1 > 0 {
                    if l1 >= 1 {
                        let y = p[1] + l1;
                        x += dir1[0];
                        z += dir1[2];
                        if t.log(g, [x, y, z], None) {
                            top = Some(y + 1);
                        }
                    }
                    l1 += 1;
                    k1 -= 1;
                }
                if let Some(y) = top {
                    list.push(att([x, y, z], 0, false));
                }
            }
            list
        }
        "giant_trunk_placer" | "mega_jungle_trunk_placer" => {
            let b = up(p, -1);
            t.dirt(g, b);
            t.dirt(g, add(b, [1, 0, 0]));
            t.dirt(g, add(b, [0, 0, 1]));
            t.dirt(g, add(b, [1, 0, 1]));
            for i in 0..h {
                t.log_if_free(g, add(p, [0, i, 0]));
                if i < h - 1 {
                    t.log_if_free(g, add(p, [1, i, 0]));
                    t.log_if_free(g, add(p, [1, i, 1]));
                    t.log_if_free(g, add(p, [0, i, 1]));
                }
            }
            let mut list = vec![att(up(p, h), 0, true)];
            if typ(tp) == "mega_jungle_trunk_placer" {
                let mut i = h - 2 - g.r.int(4);
                while i > h / 2 {
                    let f = g.r.float() * std::f32::consts::PI * 2.0;
                    let (mut j, mut k) = (0, 0);
                    for l in 0..5 {
                        j = (1.5 + mth_cos(f) * l as f32) as i32;
                        k = (1.5 + mth_sin(f) * l as f32) as i32;
                        t.log(g, add(p, [j, i - 3 + l / 2, k]), None);
                    }
                    list.push(att(add(p, [j, i, k]), -2, false));
                    i -= 2 + g.r.int(4);
                }
            }
            list
        }
        "dark_oak_trunk_placer" => {
            let mut list = vec![];
            let b = up(p, -1);
            t.dirt(g, b);
            t.dirt(g, add(b, [1, 0, 0]));
            t.dirt(g, add(b, [0, 0, 1]));
            t.dirt(g, add(b, [1, 0, 1]));
            let dir = g.r.horizontal();
            let i = h - g.r.int(4);
            let mut j = 2 - g.r.int(3);
            let (k, l, i1) = (p[0], p[1], p[2]);
            let (mut j1, mut k1) = (k, i1);
            let l1 = l + h - 1;
            for i2 in 0..h {
                if i2 >= i && j > 0 {
                    j1 += dir[0];
                    k1 += dir[2];
                    j -= 1;
                }
                let q = [j1, l + i2, k1];
                if air_or_leaves(g, q) {
                    t.log(g, q, None);
                    t.log(g, add(q, [1, 0, 0]), None);
                    t.log(g, add(q, [0, 0, 1]), None);
                    t.log(g, add(q, [1, 0, 1]), None);
                }
            }
            list.push(att([j1, l1, k1], 0, true));
            for l2 in -1..=2 {
                for i3 in -1..=2 {
                    if (l2 < 0 || l2 > 1 || i3 < 0 || i3 > 1) && g.r.int(3) <= 0 {
                        let j3 = g.r.int(3) + 2;
                        for k2 in 0..j3 {
                            t.log(g, [k + l2, l1 - k2 - 1, i1 + i3], None);
                        }
                        list.push(att([k + l2, l1, i1 + i3], 0, false));
                    }
                }
            }
            list
        }
        "fancy_trunk_placer" => fancy_trunk(g, t, h, p),
        "bending_trunk_placer" => {
            let dir = g.r.horizontal();
            let i = h - 1;
            let mut m = p;
            t.dirt(g, up(m, -1));
            let mut list = vec![];
            let min_leaves = gi(tp, "min_height_for_leaves", 1);
            for j in 0..=i {
                if j + 1 >= i + g.r.int(2) {
                    m = add(m, dir);
                }
                if valid_tree_pos(g, m) {
                    t.log(g, m, None);
                }
                if j >= min_leaves {
                    list.push(att(m, 0, false));
                }
                m = up(m, 1);
            }
            let l = sample(g, tp, "bend_length", 1);
            for _ in 0..=l {
                if valid_tree_pos(g, m) {
                    t.log(g, m, None);
                }
                list.push(att(m, 0, false));
                m = add(m, dir);
            }
            list
        }
        "upwards_branching_trunk_placer" => {
            let mut list = vec![];
            let prob = num(tp.get("place_branch_per_log_probability"), 0.5) as f32;
            for i in 0..h {
                let y = p[1] + i;
                let q = [p[0], y, p[2]];
                if t.log(g, q, None) && i < h - 1 && g.r.float() < prob {
                    let dir = g.r.horizontal();
                    let k = sample(g, tp, "extra_branch_length", 0);
                    let l = (k - sample(g, tp, "extra_branch_length", 0) - 1).max(0);
                    let steps = sample(g, tp, "extra_branch_steps", 1);
                    // placeBranch
                    let (mut x, mut z) = (q[0], q[2]);
                    let mut iy = y + l;
                    let mut ll = l;
                    let mut st = steps;
                    while ll < h && st > 0 {
                        if ll >= 1 {
                            let yy = y + ll;
                            x += dir[0];
                            z += dir[2];
                            iy = yy;
                            if t.log(g, [x, yy, z], None) {
                                iy = yy + 1;
                            }
                            list.push(att([x, yy, z], 0, false));
                        }
                        ll += 1;
                        st -= 1;
                    }
                    if iy - y > 1 {
                        list.push(att([x, iy, z], 0, false));
                        list.push(att([x, iy - 2, z], 0, false));
                    }
                }
                if i == h - 1 {
                    list.push(att([p[0], y + 1, p[2]], 0, false));
                }
            }
            list
        }
        "cherry_trunk_placer" => {
            t.dirt(g, up(p, -1));
            let so = tp.get("branch_start_offset_from_top").unwrap_or(&Value::Null);
            let (smin, smax) = (gi(so, "min_inclusive", -4), gi(so, "max_inclusive", -3));
            let i = (h - 1 + g.r.between(smin, smax)).max(0);
            let mut j = (h - 1 + g.r.between(smin, smax - 1)).max(0);
            if j >= i {
                j += 1;
            }
            let k = sample(g, tp, "branch_count", 1);
            let three = k == 3;
            let two = k >= 2;
            let l = if three { h } else if two { i.max(j) + 1 } else { i + 1 };
            for i1 in 0..l {
                t.log(g, up(p, i1), None);
            }
            let mut list = vec![];
            if three {
                list.push(att(up(p, l), 0, false));
            }
            let dir = g.r.horizontal();
            list.push(cherry_branch(g, t, tp, h, p, dir, i, i < l - 1));
            if two {
                list.push(cherry_branch(g, t, tp, h, p, [-dir[0], 0, -dir[2]], j, j < l - 1));
            }
            list
        }
        "poplar_trunk_placer" => {
            // 26.x: a straight trunk with a few short side branches below the crown (approximation)
            t.dirt(g, up(p, -1));
            for i in 0..h {
                t.log(g, up(p, i), None);
            }
            let n = sample(g, tp, "branch_amount", 1);
            let above = gi(tp, "trunk_height_above_branches", 4);
            for _ in 0..n {
                let dir = g.r.horizontal();
                let y = (h - above - 1 - g.r.int(3)).max(2);
                t.log(g, add(up(p, y), dir), Some(axis_of(dir)));
            }
            vec![att(up(p, h), 0, false)]
        }
        _ => {
            // straight (and anything unknown)
            t.dirt(g, up(p, -1));
            for i in 0..h {
                t.log(g, up(p, i), None);
            }
            vec![att(up(p, h), 0, false)]
        }
    }
}

fn cherry_branch<'a>(g: &mut Gen<'a>, t: &mut T<'a>, tp: &'a Value, h: i32, p: P, dir: P, start: i32, extend: bool) -> Att {
    let mut m = up(p, start);
    let i = h - 1 + sample(g, tp, "branch_end_offset_from_top", 0);
    let flag = extend || i < start;
    let j = sample(g, tp, "branch_horizontal_length", 2) + flag as i32;
    let target = [p[0] + dir[0] * j, p[1] + i, p[2] + dir[2] * j];
    let k = if flag { 2 } else { 1 };
    let ax = axis_of(dir);
    for _ in 0..k {
        m = add(m, dir);
        t.log(g, m, Some(ax));
    }
    let vdir = if target[1] > m[1] { [0, 1, 0] } else { [0, -1, 0] };
    loop {
        let dist = (target[0] - m[0]).abs() + (target[1] - m[1]).abs() + (target[2] - m[2]).abs();
        if dist == 0 {
            return Att { pos: up(target, 1), radius: 0, double: false };
        }
        let f1 = (target[1] - m[1]).abs() as f32 / dist as f32;
        let vert = g.r.float() < f1;
        m = add(m, if vert { vdir } else { dir });
        t.log(g, m, if vert { None } else { Some(ax) });
    }
}

fn fancy_trunk<'a>(g: &mut Gen<'a>, t: &mut T<'a>, h: i32, p: P) -> Vec<Att> {
    let j = h + 2;
    let k = ((j as f64) * 0.618).floor() as i32;
    t.dirt(g, up(p, -1));
    let l = 1.min((1.382 + (j as f64 / 13.0).powi(2)).floor() as i32);
    let i1 = p[1] + k;
    let mut j1 = j - 5;
    let mut list: Vec<(P, i32)> = vec![(up(p, j1), i1)];
    fn shape(height: i32, y: i32) -> f32 {
        if (y as f32) < height as f32 * 0.3 {
            return -1.0;
        }
        let f = height as f32 / 2.0;
        let f1 = f - y as f32;
        let mut f2 = (f * f - f1 * f1).sqrt();
        if f1 == 0.0 {
            f2 = f;
        } else if f1.abs() >= f {
            return 0.0;
        }
        f2 * 0.5
    }
    while j1 >= 0 {
        let f = shape(j, j1);
        if f >= 0.0 {
            for _ in 0..l {
                let d2 = f as f64 * (g.r.float() as f64 + 0.328);
                let d3 = (g.r.float() * 2.0) as f64 * std::f64::consts::PI;
                let d4 = d2 * d3.sin() + 0.5;
                let d5 = d2 * d3.cos() + 0.5;
                let b = add(p, [d4.floor() as i32, j1 - 1, d5.floor() as i32]);
                let b1 = up(b, 5);
                if limb(g, t, b, b1, false) {
                    let (l1, i2) = (p[0] - b[0], p[2] - b[2]);
                    let d6 = b[1] as f64 - ((l1 * l1 + i2 * i2) as f64).sqrt() * 0.381;
                    let j2 = if d6 > i1 as f64 { i1 } else { d6 as i32 };
                    let b2 = [p[0], j2, p[2]];
                    if limb(g, t, b2, b, false) {
                        list.push((b, b2[1]));
                    }
                }
            }
        }
        j1 -= 1;
    }
    limb(g, t, p, up(p, k), true);
    let trim = |local: i32| local as f64 >= j as f64 * 0.2;
    for (pos, base) in &list {
        let b = [p[0], *base, p[2]];
        if b != *pos && trim(base - p[1]) {
            limb(g, t, b, *pos, true);
        }
    }
    list.iter().filter(|(_, base)| trim(base - p[1])).map(|(pos, _)| Att { pos: *pos, radius: 0, double: false }).collect()
}

fn limb<'a>(g: &mut Gen<'a>, t: &mut T<'a>, s: P, e: P, place: bool) -> bool {
    if !place && s == e {
        return true;
    }
    let d = [e[0] - s[0], e[1] - s[1], e[2] - s[2]];
    let n = d[0].abs().max(d[1].abs()).max(d[2].abs());
    let (f, f1, f2) = (d[0] as f32 / n as f32, d[1] as f32 / n as f32, d[2] as f32 / n as f32);
    for j in 0..=n {
        let q = add(s, [(0.5 + j as f32 * f).floor() as i32, (0.5 + j as f32 * f1).floor() as i32, (0.5 + j as f32 * f2).floor() as i32]);
        if place {
            let (ax, az) = ((q[0] - s[0]).abs(), (q[2] - s[2]).abs());
            let m = ax.max(az);
            let axis = if m > 0 { if ax == m { "x" } else { "z" } } else { "y" };
            t.log(g, q, Some(axis));
        } else if !is_free(g, q) {
            return false;
        }
    }
    true
}

fn leaves_row<'a>(g: &mut Gen<'a>, t: &mut T<'a>, fp: &Value, pos: P, range: i32, y: i32, large: bool) {
    let i = large as i32;
    for dx in -range..=range + i {
        for dz in -range..=range + i {
            if !skip_signed(g, fp, dx, y, dz, range, large) {
                t.leaf(g, add(pos, [dx, y, dz]));
            }
        }
    }
}
fn skip_signed(g: &mut Gen, fp: &Value, dx: i32, y: i32, dz: i32, range: i32, large: bool) -> bool {
    if typ(fp) == "dark_oak_foliage_placer" && y == 0 && large && (dx == -range || dx >= range) && (dz == -range || dz >= range) {
        return true;
    }
    let (i, j) = if large { (dx.abs().min((dx - 1).abs()), dz.abs().min((dz - 1).abs())) } else { (dx.abs(), dz.abs()) };
    skip(g, fp, i, y, j, range, large)
}
fn skip(g: &mut Gen, fp: &Value, dx: i32, y: i32, dz: i32, range: i32, large: bool) -> bool {
    match typ(fp) {
        "blob_foliage_placer" => dx == range && dz == range && (g.r.int(2) == 0 || y == 0),
        "bush_foliage_placer" => dx == range && dz == range && g.r.int(2) == 0,
        "fancy_foliage_placer" => (dx as f32 + 0.5).powi(2) + (dz as f32 + 0.5).powi(2) > (range * range) as f32,
        "jungle_foliage_placer" | "mega_pine_foliage_placer" => dx + dz >= 7 || dx * dx + dz * dz > range * range,
        "spruce_foliage_placer" | "pine_foliage_placer" => dx == range && dz == range && range > 0,
        "acacia_foliage_placer" => {
            if y == 0 { (dx > 1 || dz > 1) && dx != 0 && dz != 0 } else { dx == range && dz == range && range > 0 }
        }
        "dark_oak_foliage_placer" => {
            if y == -1 && !large { dx == range && dz == range } else if y == 1 { dx + dz > range * 2 - 2 } else { false }
        }
        "cherry_foliage_placer" => {
            if y == -1 && (dx == range || dz == range) && g.r.float() < num(fp.get("wide_bottom_layer_hole_chance"), 0.0) as f32 {
                return true;
            }
            let corner = dx == range && dz == range;
            let ch = num(fp.get("corner_hole_chance"), 0.0) as f32;
            if range > 2 { corner || dx + dz > range * 2 - 2 && g.r.float() < ch } else { corner && g.r.float() < ch }
        }
        "poplar_foliage_placer" => {
            (dx == range && dz == range) || (range > 0 && (dx == range || dz == range) && g.r.float() < num(fp.get("side_hole_chance"), 0.0) as f32)
        }
        _ => false,
    }
}

fn foliage<'a>(g: &mut Gen<'a>, t: &mut T<'a>, fp: &'a Value, _free: i32, a: Att, fh: i32, fr: i32) {
    let off = sample(g, fp, "offset", 0);
    let large = a.double;
    match typ(fp) {
        "blob_foliage_placer" => {
            let mut i = off;
            while i >= off - fh {
                let j = (fr + a.radius - 1 - i / 2).max(0);
                leaves_row(g, t, fp, a.pos, j, i, large);
                i -= 1;
            }
        }
        "fancy_foliage_placer" => {
            let mut i = off;
            while i >= off - fh {
                let j = fr + if i != off && i != off - fh { 1 } else { 0 };
                leaves_row(g, t, fp, a.pos, j, i, large);
                i -= 1;
            }
        }
        "bush_foliage_placer" => {
            let mut i = off;
            while i >= off - fh {
                let j = fr + a.radius - 1 - i;
                leaves_row(g, t, fp, a.pos, j, i, large);
                i -= 1;
            }
        }
        "jungle_foliage_placer" => {
            let n = if large { fh } else { 1 + g.r.int(2) };
            let mut j = off;
            while j >= off - n {
                let k = fr + a.radius + 1 - j;
                leaves_row(g, t, fp, a.pos, k, j, large);
                j -= 1;
            }
        }
        "spruce_foliage_placer" => {
            let mut i = g.r.int(2);
            let mut j = 1;
            let mut k = 0;
            let mut l = off;
            while l >= -fh {
                leaves_row(g, t, fp, a.pos, i, l, large);
                if i >= j {
                    i = k;
                    k = 1;
                    j = (j + 1).min(fr + a.radius);
                } else {
                    i += 1;
                }
                l -= 1;
            }
        }
        "pine_foliage_placer" => {
            let mut i = 0;
            let mut j = off;
            while j >= off - fh {
                leaves_row(g, t, fp, a.pos, i, j, large);
                if i >= 1 && j == off - fh + 1 {
                    i -= 1;
                } else if i < fr + a.radius {
                    i += 1;
                }
                j -= 1;
            }
        }
        "mega_pine_foliage_placer" => {
            let mut i = 0;
            let by = a.pos[1];
            for j in (by - fh + off)..=(by + off) {
                let k = by - j;
                let l = fr + a.radius + ((k as f32 / fh as f32) * 3.5).floor() as i32;
                let i1 = if k > 0 && l == i && (j & 1) == 0 { l + 1 } else { l };
                leaves_row(g, t, fp, [a.pos[0], j, a.pos[2]], i1, 0, large);
                i = l;
            }
        }
        "acacia_foliage_placer" => {
            let b = up(a.pos, off);
            leaves_row(g, t, fp, b, fr + a.radius, -1 - fh, large);
            leaves_row(g, t, fp, b, fr - 1, -fh, large);
            leaves_row(g, t, fp, b, fr + a.radius - 1, 0, large);
        }
        "dark_oak_foliage_placer" => {
            let b = up(a.pos, off);
            if large {
                leaves_row(g, t, fp, b, fr + 2, -1, large);
                leaves_row(g, t, fp, b, fr + 3, 0, large);
                leaves_row(g, t, fp, b, fr + 2, 1, large);
                if g.r.boolean() {
                    leaves_row(g, t, fp, b, fr, 2, large);
                }
            } else {
                leaves_row(g, t, fp, b, fr + 2, -1, large);
                leaves_row(g, t, fp, b, fr + 1, 0, large);
            }
        }
        "random_spread_foliage_placer" => {
            let n = gi(fp, "leaf_placement_attempts", 128);
            for _ in 0..n {
                let dx = g.r.int(fr) - g.r.int(fr);
                let dy = g.r.int(fh) - g.r.int(fh);
                let dz = g.r.int(fr) - g.r.int(fr);
                t.leaf(g, add(a.pos, [dx, dy, dz]));
            }
        }
        "cherry_foliage_placer" => {
            let b = up(a.pos, off);
            let i = fr + a.radius - 1;
            leaves_row(g, t, fp, b, i - 2, fh - 3, large);
            leaves_row(g, t, fp, b, i - 1, fh - 4, large);
            let mut j = fh - 5;
            while j >= 0 {
                leaves_row(g, t, fp, b, i, j, large);
                j -= 1;
            }
            let hc = num(fp.get("hanging_leaves_chance"), 0.0) as f32;
            let he = num(fp.get("hanging_leaves_extension_chance"), 0.0) as f32;
            hanging_row(g, t, fp, b, i, -1, large, hc, he);
            hanging_row(g, t, fp, b, i - 1, -2, large, hc, he);
        }
        "poplar_foliage_placer" => {
            // 26.x: a tall narrow crown (approximation of the poplar shape)
            let top = up(a.pos, off);
            let total = fh + fr;
            for i in 0..=total {
                let y = 1 - i;
                let range = if i == 0 || i == total { 0 } else if i <= 1 || i >= total - 1 { 1 } else { 2 };
                leaves_row(g, t, fp, top, range, y, large);
            }
        }
        _ => {
            let mut i = off;
            while i >= off - fh {
                leaves_row(g, t, fp, a.pos, (fr + a.radius - 1 - i / 2).max(0), i, large);
                i -= 1;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn hanging_row<'a>(g: &mut Gen<'a>, t: &mut T<'a>, fp: &Value, pos: P, range: i32, y: i32, large: bool, hc: f32, he: f32) {
    leaves_row(g, t, fp, pos, range, y, large);
    let i = large as i32;
    let below = up(pos, -1);
    for d in HORIZ {
        let cw = [-d[2], 0, d[0]]; // clockwise (seen from above)
        let positive = cw[0] + cw[2] > 0;
        let j = if positive { range + i } else { range };
        let mut m = add(add(up(pos, y - 1), [cw[0] * j, 0, cw[2] * j]), [-d[0] * range, 0, -d[2] * range]);
        let mut k = -range;
        while k < range + i {
            let set = t.leafset.contains(&up(m, 1));
            if set && ext(g, t, hc, below, m) {
                ext(g, t, he, below, up(m, -1));
            }
            k += 1;
            m = add(m, d);
        }
    }
}
fn ext<'a>(g: &mut Gen<'a>, t: &mut T<'a>, chance: f32, log: P, p: P) -> bool {
    if (p[0] - log[0]).abs() + (p[1] - log[1]).abs() + (p[2] - log[2]).abs() >= 7 {
        return false;
    }
    if g.r.float() > chance {
        return false;
    }
    t.leaf(g, p)
}

/// MangroveRootPlacer, simplified: roots spread from the trunk base down to the ground.
fn mangrove_roots<'a>(g: &mut Gen<'a>, t: &mut T<'a>, rp: &'a Value, origin: P, trunk: P) -> bool {
    let mp = rp.get("mangrove_root_placement").unwrap_or(&Value::Null);
    let max_len = gi(mp, "max_root_length", 15);
    let max_w = gi(mp, "max_root_width", 8);
    let skew = num(mp.get("random_skew_chance"), 0.2) as f32;
    let can = mp.get("can_grow_through");
    let ok = |g: &mut Gen<'a>, p: P| -> bool {
        if valid_tree_pos(g, p) {
            return true;
        }
        let b = g.get(p);
        match can.and_then(|c| c.as_str()) {
            Some(s) if s.starts_with('#') => g.tag(b, s),
            _ => false,
        }
    };
    let mut positions = vec![];
    let mut pos = trunk;
    while pos[1] > origin[1] {
        positions.push(pos);
        pos = up(pos, -1);
    }
    positions.push(pos);
    for d in HORIZ {
        let start = add(trunk, d);
        let mut path = vec![];
        if !root_path(g, &ok, start, d, trunk, &mut path, 0, max_len, max_w, skew) {
            return false;
        }
        positions.extend(path);
    }
    let rprov = rp.get("root_provider").unwrap_or(&Value::Null);
    let muddy: Vec<String> = list_of(mp.get("muddy_roots_in")).iter().filter_map(|x| x.as_str()).map(crate::blocks::ns).collect();
    let mprov = mp.get("muddy_roots_provider");
    let above = rp.get("above_root_placement");
    for p in positions {
        let b = g.get(p);
        let in_mud = muddy.iter().any(|m| m == g.reg.name(b));
        let v = if in_mud { mprov.unwrap_or(rprov) } else { rprov };
        if let Some(mut s) = g.provide(v, p) {
            if g.prop(s, "waterlogged").is_some() {
                let w = g.flags_of(b) & 2 != 0;
                s = g.with(s, "waterlogged", if w { "true" } else { "false" });
            }
            t.roots.push(p);
            g.set(p, s);
            if let Some(a) = above {
                let q = up(p, 1);
                if g.r.float() < num(a.get("above_root_placement_chance"), 0.0) as f32 && g.is_air(q) {
                    if let Some(s2) = g.provide(a.get("above_root_provider").unwrap_or(&Value::Null), q) {
                        g.set(q, s2);
                    }
                }
            }
        }
    }
    true
}
#[allow(clippy::too_many_arguments)]
fn root_path<'a>(g: &mut Gen<'a>, ok: &dyn Fn(&mut Gen<'a>, P) -> bool, p: P, dir: P, trunk: P, out: &mut Vec<P>, len: i32, max_len: i32, max_w: i32, skew: f32) -> bool {
    if len == max_len || out.len() as i32 > max_len {
        return false;
    }
    let mut q = p;
    let mut l = len;
    loop {
        if !ok(g, q) {
            return true; // hit something that stops roots
        }
        out.push(q);
        let below = up(q, -1);
        if !ok(g, below) {
            return true;
        }
        l += 1;
        if l >= max_len {
            return false;
        }
        let dx = (q[0] - trunk[0]).abs() + (q[2] - trunk[2]).abs();
        q = if dx < max_w && g.r.float() < skew { add(below, dir) } else { below };
    }
}

// ---------------------------------------------------------------- decorators

fn decorate<'a>(g: &mut Gen<'a>, dv: &'a Value, logs: &[P], leaves: &[P], roots: &[P]) {
    let prob = num(dv.get("probability"), 1.0) as f32;
    match typ(dv) {
        "beehive" => {
            if logs.is_empty() {
                return;
            }
            if g.r.float() >= prob {
                return;
            }
            let i = if !leaves.is_empty() { (leaves[0][1] - 1).max(logs[0][1] + 1) } else {
                let a = logs[0][1] + 1 + g.r.int(3);
                a.min(logs[logs.len() - 1][1])
            };
            let dirs = [[1, 0, 0], [0, 0, 1], [-1, 0, 0]];
            let mut list: Vec<P> = logs.iter().filter(|p| p[1] == i).flat_map(|p| dirs.iter().map(move |d| add(*p, *d))).collect();
            if list.is_empty() {
                return;
            }
            g.r.shuffle(&mut list);
            for q in list {
                if g.is_air(q) && g.is_air(add(q, [0, 0, 1])) {
                    let s = g.parse("minecraft:bee_nest[facing=south]");
                    g.set(q, s);
                    let n = 2 + g.r.int(2);
                    for _ in 0..n {
                        g.r.int(599);
                    }
                    break;
                }
            }
        }
        "leave_vine" => {
            for &p in leaves {
                for (d, face) in [([-1, 0, 0], "east"), ([1, 0, 0], "west"), ([0, 0, -1], "south"), ([0, 0, 1], "north")] {
                    if g.r.float() < prob {
                        let b = add(p, d);
                        if g.is_air(b) {
                            hanging_vine(g, b, face);
                        }
                    }
                }
            }
        }
        "trunk_vine" => {
            for &p in logs {
                for (d, face) in [([-1, 0, 0], "east"), ([1, 0, 0], "west"), ([0, 0, -1], "south"), ([0, 0, 1], "north")] {
                    if g.r.int(3) > 0 {
                        let b = add(p, d);
                        if g.is_air(b) {
                            let s = vine(g, face);
                            g.set(b, s);
                        }
                    }
                }
            }
        }
        "cocoa" => {
            if g.r.float() >= prob || logs.is_empty() {
                return;
            }
            let i = logs[0][1];
            for &p in logs.iter().filter(|p| p[1] - i <= 2) {
                for d in HORIZ {
                    if g.r.float() <= 0.25 {
                        let b = add(p, [-d[0], 0, -d[2]]);
                        if g.is_air(b) {
                            let age = g.r.int(3);
                            let s = g.parse(&format!("minecraft:cocoa[age={},facing={}]", age, dir_name(d)));
                            g.set(b, s);
                        }
                    }
                }
            }
        }
        "alter_ground" => {
            let list = lowest(logs, roots);
            if list.is_empty() {
                return;
            }
            let i = list[0][1];
            let pv = dv.get("provider").unwrap_or(&Value::Null);
            for p in list.iter().filter(|p| p[1] == i) {
                for c in [[-1, 0, -1], [2, 0, -1], [-1, 0, 2], [2, 0, 2]] {
                    circle(g, pv, add(*p, c));
                }
                for _ in 0..5 {
                    let k = g.r.int(64);
                    let (l, i1) = (k % 8, k / 8);
                    if l == 0 || l == 7 || i1 == 0 || i1 == 7 {
                        circle(g, pv, add(*p, [-3 + l, 0, -3 + i1]));
                    }
                }
            }
        }
        "attached_to_leaves" | "attached_to_logs" => {
            let src = if typ(dv) == "attached_to_leaves" { leaves } else { logs };
            let mut list = src.to_vec();
            g.r.shuffle(&mut list);
            let dirs: Vec<P> = list_of(dv.get("directions")).iter().map(|x| dir_of(x.as_str().unwrap_or("down"))).collect();
            if dirs.is_empty() {
                return;
            }
            let (ex, ey) = (gi(dv, "exclusion_radius_xz", 0), gi(dv, "exclusion_radius_y", 0));
            let need = gi(dv, "required_empty_blocks", 1);
            let leaves_mode = typ(dv) == "attached_to_leaves";
            let mut excl: HashSet<P> = HashSet::new();
            let bp = dv.get("block_provider").unwrap_or(&Value::Null);
            for p in list {
                let d = dirs[g.r.int(dirs.len() as i32) as usize];
                let b = add(p, d);
                if leaves_mode {
                    if excl.contains(&b) || g.r.float() >= prob {
                        continue;
                    }
                    if !(1..=need).all(|i| g.is_air([p[0] + d[0] * i, p[1] + d[1] * i, p[2] + d[2] * i])) {
                        continue;
                    }
                    for x in -ex..=ex {
                        for y in -ey..=ey {
                            for z in -ex..=ex {
                                excl.insert(add(b, [x, y, z]));
                            }
                        }
                    }
                    if let Some(s) = g.provide(bp, b) {
                        g.set(b, s);
                    }
                } else if g.r.float() <= prob && g.is_air(b) {
                    if let Some(s) = g.provide(bp, b) {
                        g.set(b, s);
                    }
                }
            }
        }
        "place_on_ground" => {
            let list = lowest(logs, roots);
            if list.is_empty() {
                return;
            }
            let b = list[0];
            let (mut x0, mut x1, mut z0, mut z1) = (b[0], b[0], b[2], b[2]);
            for p in list.iter().filter(|p| p[1] == b[1]) {
                x0 = x0.min(p[0]);
                x1 = x1.max(p[0]);
                z0 = z0.min(p[2]);
                z1 = z1.max(p[2]);
            }
            let (r, h) = (gi(dv, "radius", 2), gi(dv, "height", 1));
            let tries = gi(dv, "tries", 128);
            let pv = dv.get("block_state_provider").unwrap_or(&Value::Null);
            for _ in 0..tries {
                let x = g.r.between(x0 - r, x1 + r);
                let y = g.r.between(b[1] - h, b[1] + h);
                let z = g.r.between(z0 - r, z1 + r);
                let m = [x, y, z];
                let a = up(m, 1);
                let an = g.name_at(a);
                if (g.is_air(a) || an == "vine") && g.sturdy(m) && g.height(3, x, z) <= a[1] {
                    if let Some(s) = g.provide(pv, a) {
                        g.set(a, s);
                    }
                }
            }
        }
        "pale_moss" => {
            let mut list = logs.to_vec();
            g.r.shuffle(&mut list);
            if list.is_empty() {
                return;
            }
            let mut b = list[0];
            for p in &list {
                if p[1] < b[1] {
                    b = *p;
                }
            }
            if g.r.float() < num(dv.get("ground_probability"), 0.0) as f32 {
                let d = g.d;
                if let Some(f) = d.features.get("minecraft:pale_moss_patch") {
                    let top = g.top.take();
                    g.place_cf(f, up(b, 1));
                    g.top = top;
                }
            }
            let tp = num(dv.get("trunk_probability"), 0.0) as f32;
            for &p in logs {
                if g.r.float() < tp {
                    let q = up(p, -1);
                    if g.is_air(q) {
                        moss_hanger(g, q);
                    }
                }
            }
            let lp = num(dv.get("leaves_probability"), 0.0) as f32;
            for &p in leaves {
                if g.r.float() < lp {
                    let q = up(p, -1);
                    if g.is_air(q) {
                        moss_hanger(g, q);
                    }
                }
            }
        }
        "creaking_heart" => {
            if logs.is_empty() || g.r.float() >= prob {
                return;
            }
            let mut list = logs.to_vec();
            g.r.shuffle(&mut list);
            for p in list {
                if ALL_DIRS.iter().all(|d| { let q = add(p, *d); g.flags_at(q) & 64 != 0 }) {
                    let s = g.parse("minecraft:creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]");
                    g.set(p, s);
                    break;
                }
            }
        }
        _ => {}
    }
}

fn lowest(logs: &[P], roots: &[P]) -> Vec<P> {
    if roots.is_empty() {
        logs.to_vec()
    } else if !logs.is_empty() && roots[0][1] == logs[0][1] {
        let mut v = logs.to_vec();
        v.extend_from_slice(roots);
        v
    } else {
        roots.to_vec()
    }
}
fn circle<'a>(g: &mut Gen<'a>, pv: &'a Value, p: P) {
    for i in -2..=2 {
        for j in -2..=2 {
            if (i as i32).abs() != 2 || (j as i32).abs() != 2 {
                let q = add(p, [i, 0, j]);
                for k in (-3..=2).rev() {
                    let b = up(q, k);
                    if g.tag_at(b, "substrate_overworld") {
                        if let Some(s) = g.provide(pv, q) {
                            g.set(b, s);
                        }
                        break;
                    }
                    if !g.is_air(b) && k < 0 {
                        break;
                    }
                }
            }
        }
    }
}
pub fn vine(g: &mut Gen, face: &str) -> u16 {
    let s = g.parse("minecraft:vine");
    g.with(s, face, "true")
}
fn hanging_vine(g: &mut Gen, p: P, face: &str) {
    let s = vine(g, face);
    g.set(p, s);
    let mut b = up(p, -1);
    let mut i = 4;
    while g.is_air(b) && i > 0 {
        g.set(b, s);
        b = up(b, -1);
        i -= 1;
    }
}
fn moss_hanger(g: &mut Gen, mut p: P) {
    let mid = g.parse("minecraft:pale_hanging_moss[tip=false]");
    let tip = g.parse("minecraft:pale_hanging_moss[tip=true]");
    while g.is_air(up(p, -1)) && !((g.r.float() as f64) < 0.5) {
        g.set(p, mid);
        p = up(p, -1);
    }
    g.set(p, tip);
}

// ---------------------------------------------------------------- fallen trees

pub fn fallen_tree<'a>(g: &mut Gen<'a>, cf: &'a Value, origin: P) -> bool {
    let tp = cf.get("trunk_provider").unwrap_or(&Value::Null);
    // stump
    let stump = match g.provide(tp, origin) { Some(s) => s, None => return true };
    g.set(origin, stump);
    if let Some(decs) = cf.get("stump_decorators").and_then(|x| x.as_array()) {
        for d in decs {
            decorate(g, d, &[origin], &[], &[]);
        }
    }
    let dir = g.r.horizontal();
    let len = sample(g, cf, "log_length", 4) - 2;
    let k = 2 + g.r.int(2);
    let mut m = [origin[0] + dir[0] * k, origin[1], origin[2] + dir[2] * k];
    // ground height for the log
    m = up(m, 1);
    for _ in 0..6 {
        if valid_tree_pos(g, m) && g.sturdy(up(m, -1)) {
            break;
        }
        m = up(m, -1);
    }
    // can the whole log go here?
    let mut over = 0;
    let mut q = m;
    for _ in 0..len {
        if !valid_tree_pos(g, q) {
            return true;
        }
        if !g.sturdy(up(q, -1)) {
            over += 1;
            if over > 2 {
                return true;
            }
        } else {
            over = 0;
        }
        q = add(q, dir);
    }
    let mut placed = vec![];
    let ax = axis_of(dir);
    for _ in 0..len {
        if let Some(mut s) = g.provide(tp, m) {
            if g.prop(s, "axis").is_some() {
                s = g.with(s, "axis", ax);
            }
            g.set(m, s);
            placed.push(m);
        }
        m = add(m, dir);
    }
    let set = java_set_order(&placed);
    if let Some(decs) = cf.get("log_decorators").and_then(|x| x.as_array()) {
        let mut logs = set.clone();
        logs.sort_by_key(|p| p[1]);
        for d in decs {
            decorate(g, d, &logs, &[], &[]);
        }
    }
    true
}
