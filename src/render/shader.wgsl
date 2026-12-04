// The one quad pipeline (ART_DIRECTION §7.2-§7.4): oriented SDF quads,
// sRGB instance colours linearised here, premultiplied output so that
// (rgb, a) composites "over" and (rgb, 0) adds light. Palette constants
// (INK, ...) are prepended at pipeline creation from `palette.rs`.

const RECT: u32 = 0u;
const CHAMFER: u32 = 1u;
const CIRCLE: u32 = 2u;
const ARC: u32 = 3u;
const TRIANGLE: u32 = 4u;
const DIAMOND: u32 = 5u;
const HEXAGON: u32 = 6u;
const CHEVRON: u32 = 7u;
const CAPSULE: u32 = 8u;
const GLINT: u32 = 9u;
const BULLET_ORB: u32 = 10u;
const BULLET_RICE: u32 = 11u;
const RETICLE: u32 = 12u;
const GRADIENT_V: u32 = 13u;
const STRIPES: u32 = 14u;

const ADDITIVE: u32 = 256u;
const DASHED: u32 = 512u;
const GLOW_FROM_FILL: u32 = 1024u;
const VIGNETTE_MOD: u32 = 2048u;
const GLOW_ONLY: u32 = 4096u;

const AA_PAD: f32 = 1.5;
const RETICLE_EXTENT: f32 = 10.5;

struct VIn {
    @location(0) corner: vec2<f32>,
};

struct IIn {
    @location(1) center: vec2<f32>,
    @location(2) half: vec2<f32>,
    @location(3) rot: f32,
    @location(4) shape: u32,
    @location(5) p: vec4<f32>,
    @location(6) c1: vec4<f32>,
    @location(7) c2: vec4<f32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) half: vec2<f32>,
    @location(2) @interpolate(flat) shape: u32,
    @location(3) @interpolate(flat) p: vec4<f32>,
    @location(4) @interpolate(flat) c1: vec4<f32>,
    @location(5) @interpolate(flat) c2: vec4<f32>,
    @location(6) field: vec2<f32>,
};

struct Bounds {
    off: vec2<f32>,
    ext: vec2<f32>,
};

// Mirror of `shapes::quad_bounds`.
fn quad_bounds(id: u32, half: vec2<f32>, p: vec4<f32>) -> Bounds {
    let m = 0.5 * p.x + p.y + AA_PAD;
    if (id == CIRCLE || id == HEXAGON) {
        let r = half.x + m;
        return Bounds(vec2(0.0), vec2(r, r));
    }
    if (id == ARC) {
        let r = half.x;
        let s = clamp(0.5 * p.w, 0.0, 1.5707964);
        let y_top = -r - m;
        let y_bot = -r * cos(s) + m;
        return Bounds(vec2(0.0, 0.5 * (y_top + y_bot)), vec2(r * sin(s) + m, 0.5 * (y_bot - y_top)));
    }
    if (id == BULLET_ORB) {
        let r = half.x + p.x + p.y + AA_PAD;
        return Bounds(vec2(0.0), vec2(r, r));
    }
    if (id == BULLET_RICE) {
        let k = p.x + p.y + AA_PAD;
        return Bounds(vec2(0.0), half + vec2(k, k));
    }
    if (id == RETICLE) {
        let r = RETICLE_EXTENT + AA_PAD;
        return Bounds(vec2(0.0), vec2(r, r));
    }
    return Bounds(vec2(0.0), half + vec2(m, m));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + vec3(0.055)) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@vertex
fn vs_main(v: VIn, i: IIn) -> VOut {
    let id = i.shape & 0xFFu;
    let b = quad_bounds(id, i.half, i.p);
    let local = b.off + v.corner * b.ext;
    let s = sin(i.rot);
    let c = cos(i.rot);
    let world = i.center + vec2(c * local.x - s * local.y, s * local.x + c * local.y);
    var out: VOut;
    out.pos = vec4(world.x / 300.0 - 1.0, 1.0 - world.y / 400.0, 0.0, 1.0);
    out.local = local;
    out.half = i.half;
    out.shape = i.shape;
    out.p = i.p;
    out.c1 = vec4(srgb_to_linear(i.c1.rgb), i.c1.a);
    out.c2 = vec4(srgb_to_linear(i.c2.rgb), i.c2.a);
    out.field = world;
    return out;
}

fn sd_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_capsule(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let h = max(half.y - half.x, 0.0);
    return length(vec2(p.x, p.y - clamp(p.y, -h, h))) - half.x;
}

// Arc of radius r centred on local -y, half-aperture a: unsigned distance.
fn sd_arc(p_in: vec2<f32>, r: f32, a: f32) -> f32 {
    let p = vec2(abs(p_in.x), -p_in.y);
    let sc = vec2(sin(a), cos(a));
    if (sc.y * p.x > sc.x * p.y) {
        return length(p - sc * r);
    }
    return abs(length(p) - r);
}

fn sd_isosceles(p_in: vec2<f32>, half: vec2<f32>) -> f32 {
    let q = vec2(half.x, 2.0 * half.y);
    let p = vec2(abs(p_in.x), p_in.y + half.y);
    let a = p - q * clamp(dot(p, q) / dot(q, q), 0.0, 1.0);
    let b = p - q * vec2(clamp(p.x / q.x, 0.0, 1.0), 1.0);
    let s = -sign(q.y);
    let d = min(vec2(dot(a, a), s * (p.x * q.y - p.y * q.x)), vec2(dot(b, b), s * (p.y - q.y)));
    return -sqrt(d.x) * sign(d.y);
}

fn sd_rhombus(p_in: vec2<f32>, b: vec2<f32>) -> f32 {
    let p = abs(p_in);
    let t = b - 2.0 * p;
    let h = clamp((t.x * b.x - t.y * b.y) / dot(b, b), -1.0, 1.0);
    let d = length(p - 0.5 * b * vec2(1.0 - h, 1.0 + h));
    return d * sign(p.x * b.y + p.y * b.x - b.x * b.y);
}

// Pointy-top regular hexagon of circumradius r.
fn sd_hexagon(p_in: vec2<f32>, r_c: f32) -> f32 {
    let k = vec3(-0.866025404, 0.5, 0.577350269);
    let r = r_c * 0.866025404;
    var p = abs(p_in.yx);
    p = p - 2.0 * min(dot(k.xy, p), 0.0) * k.xy;
    p = p - vec2(clamp(p.x, -k.z * r, k.z * r), r);
    return length(p) * sign(p.y);
}

fn sd_poly(p: vec2<f32>, v: array<vec2<f32>, 8>, n: u32) -> f32 {
    var verts = v;
    var d = dot(p - verts[0], p - verts[0]);
    var s = 1.0;
    var j = n - 1u;
    for (var i = 0u; i < n; i = i + 1u) {
        let e = verts[j] - verts[i];
        let w = p - verts[i];
        let b = w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
        d = min(d, dot(b, b));
        let c1 = p.y >= verts[i].y;
        let c2 = p.y < verts[j].y;
        let c3 = e.x * w.y > e.y * w.x;
        if ((c1 && c2 && c3) || (!c1 && !c2 && !c3)) {
            s = -s;
        }
        j = i;
    }
    return s * sqrt(d);
}

fn sdf(id: u32, p: vec2<f32>, h: vec2<f32>, w: f32) -> f32 {
    switch id {
        case 0u: { return sd_box(p, h, min(w, min(h.x, h.y))); }
        case 1u: {
            let q = abs(p);
            let plane = (q.x + q.y - (h.x + h.y - w)) * 0.70710678;
            return max(sd_box(p, h, 0.0), plane);
        }
        case 2u: { return length(p) - h.x; }
        case 3u: { return sd_arc(p, h.x, 0.5 * w); }
        case 4u: { return sd_isosceles(p, h); }
        case 5u: { return sd_rhombus(p, h); }
        case 6u: { return sd_hexagon(p, h.x); }
        case 7u: {
            let v = array<vec2<f32>, 8>(
                vec2(0.0, -h.y), vec2(h.x, h.y), vec2(0.0, h.y - w), vec2(-h.x, h.y),
                vec2(0.0), vec2(0.0), vec2(0.0), vec2(0.0));
            return sd_poly(p, v, 4u);
        }
        case 8u: { return sd_capsule(p, h); }
        case 9u: {
            let i = 0.22 * min(h.x, h.y);
            let v = array<vec2<f32>, 8>(
                vec2(0.0, -h.y), vec2(i, -i), vec2(h.x, 0.0), vec2(i, i),
                vec2(0.0, h.y), vec2(-i, i), vec2(-h.x, 0.0), vec2(-i, -i));
            return sd_poly(p, v, 8u);
        }
        default: { return sd_box(p, h, 0.0); }
    }
}

fn cov(d: f32, aa: f32) -> f32 {
    return saturate(0.5 - d / aa);
}

// Premultiplied "over".
fn over(dst: vec4<f32>, col: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4(dst.rgb * (1.0 - a) + col * a, dst.a * (1.0 - a) + a);
}

fn vignette(f: vec2<f32>) -> f32 {
    let r = length((f - vec2(300.0, 400.0)) / vec2(300.0, 400.0));
    return 1.0 - 0.45 * smoothstep(0.55, 1.05, r);
}

fn glow_term(g: vec4<f32>, gd: f32, p: vec4<f32>, aa: f32) -> vec3<f32> {
    return g.rgb * g.a * p.z * pow(1.0 - saturate(gd / p.y), 2.0) * saturate(gd / aa + 0.5);
}

@fragment
fn fs_main(v: VOut) -> @location(0) vec4<f32> {
    let id = v.shape & 0xFFu;
    let aa = max(length(dpdx(v.local)), 1e-3);
    var out = vec4(0.0);

    if (id == BULLET_ORB || id == BULLET_RICE) {
        var dc = length(v.local);
        if (id == BULLET_RICE) {
            dc = sd_capsule(v.local, v.half) + v.half.x;
        }
        let r = v.half.x;
        let d = dc - r;
        if ((v.shape & GLOW_ONLY) != 0u) {
            if (v.p.y > 0.0) {
                out = vec4(glow_term(v.c1, d - v.p.x, v.p, aa), 0.0);
            }
            return out;
        }
        out = over(out, INK.rgb, cov(d - v.p.x, aa) * INK.a);
        out = over(out, v.c1.rgb, cov(d, aa) * v.c1.a);
        out = over(out, v.c2.rgb, cov(dc - r * v.p.w, aa) * v.c2.a);
        return out;
    }

    if (id == RETICLE) {
        let r = length(v.local);
        out = over(out, VOID_C.rgb, cov(r - 4.0, aa) * VOID_C.a);
        out = over(out, v.c2.rgb, cov(r - v.half.x, aa) * v.c2.a);
        let ang = atan2(v.local.x, -v.local.y);
        let t = abs(fract(ang / 1.5707964 + 0.5) - 0.5) * 1.5707964;
        let d_arc = max(abs(r - 4.75) - 0.75, (t - 0.43633) * r);
        out = over(out, v.c1.rgb, cov(d_arc, aa) * v.c1.a);
        let q = abs(vec2(v.local.x + v.local.y, v.local.x - v.local.y) * 0.70710678);
        let along = max(q.x, q.y);
        let across = min(q.x, q.y);
        let d_tick = max(abs(along - 8.5) - 2.0, across - 0.75);
        out = over(out, RET_TICK.rgb, cov(d_tick, aa) * RET_TICK.a);
        return out;
    }

    var d: f32;
    if (id == GRADIENT_V || id == STRIPES) {
        d = sd_box(v.local, v.half, 0.0);
    } else {
        d = sdf(id, v.local, v.half, v.p.w);
    }
    var sw = 0.5 * v.p.x;
    var rgb = vec3(0.0);
    var a = 0.0;
    if ((v.shape & GLOW_ONLY) == 0u) {
        var k = 1.0;
        if (sw > 0.0 && sw < 0.5 * aa) {
            k = sw / (0.5 * aa);
            sw = 0.5 * aa;
        }
        var mask = 1.0;
        if ((v.shape & DASHED) != 0u) {
            let along = v.local.y + v.half.y + v.p.w;
            let m = along - 16.0 * floor(along / 16.0);
            mask = saturate(min(m, 10.0 - m) / aa + 0.5);
        }
        var fill_c = v.c2;
        if (id == GRADIENT_V) {
            fill_c = mix(v.c1, v.c2, saturate((v.local.y + v.half.y) / max(2.0 * v.half.y, 1e-3)));
        }
        var fill = cov(d, aa) * fill_c.a * mask;
        if (id == STRIPES) {
            let band = fract((v.local.x + v.local.y + v.p.w) / 16.0);
            fill = fill * saturate(min(band, 0.5 - band) * 11.3 / aa + 0.5);
        }
        var stroke = 0.0;
        if (sw > 0.0 && id != GRADIENT_V && id != STRIPES) {
            stroke = cov(abs(d) - sw, aa) * v.c1.a * k * mask;
        }
        rgb = fill_c.rgb * fill;
        a = fill;
        rgb = rgb * (1.0 - stroke) + v.c1.rgb * stroke;
        a = a * (1.0 - stroke) + stroke;
    }
    if (v.p.y > 0.0) {
        var g = v.c1;
        if ((v.shape & GLOW_FROM_FILL) != 0u) {
            g = v.c2;
        }
        var gd = d - sw;
        if (v.c2.a == 0.0) {
            gd = abs(d) - sw;
        }
        rgb = rgb + glow_term(g, gd, v.p, aa);
    }
    if ((v.shape & VIGNETTE_MOD) != 0u) {
        rgb = rgb * vignette(v.field);
    }
    if ((v.shape & (ADDITIVE | GLOW_ONLY)) != 0u) {
        a = 0.0;
    }
    return vec4(rgb, a);
}
