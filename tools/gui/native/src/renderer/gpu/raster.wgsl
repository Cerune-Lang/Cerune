// Geometry is in device pixels. Each invocation owns one pixel and applies the
// drawing operations in their original order, even across translucent edges.
struct Shape {
    kind: i32,
    alpha: u32,
    color: u32,
    antialias: i32,
    clip: vec4<i32>,
    p: vec4<i32>,
    extra: vec4<i32>,
}
struct Scene {
    size: vec2<u32>,
    background: u32,
    columns: u32,
    shapes: array<Shape>,
}
@group(0) @binding(0) var<storage, read> scene: Scene;
@group(0) @binding(1) var<storage, read> bins: array<u32>;
@group(0) @binding(2) var<storage, read> masks: array<u32>;
@group(0) @binding(3) var<storage, read_write> pixels: array<u32>;

fn edge(a: vec2<i32>, b: vec2<i32>) -> i32 {
    return a.x * b.y - a.y * b.x;
}

fn length2(v: vec2<i32>) -> i32 {
    return v.x * v.x + v.y * v.y;
}

fn hit(s: Shape, delta: vec2<i32>, scale: i32) -> bool {
    if s.kind == 22 {
        let radius = scale * s.p.z;
        if any(abs(delta) > vec2<i32>(radius)) { return false; }
        return u32(delta.x * delta.x) + u32(delta.y * delta.y) <= u32(radius * radius);
    }
    let d = s.p.zw - s.p.xy;
    let along = delta.x * d.x + delta.y * d.y;
    return along >= 0 && along <= scale * length2(d) && abs(edge(delta, d)) <= s.extra.z;
}

fn coverage(s: Shape, xy: vec2<i32>) -> u32 {
    let delta = xy - s.p.xy;
    if s.kind == 21 {
        let r = s.extra.x;
        let dist = max(vec2<i32>(0), max(vec2<i32>(r - 1) - delta, delta - s.p.zw + vec2<i32>(r)));
        return select(0u, s.alpha, r == 0 || length2(dist) < r * r);
    }
    if s.kind == 24 {
        let a = edge(delta, s.p.zw - s.p.xy);
        let b = edge(xy - s.p.zw, s.extra.xy - s.p.zw);
        let c = edge(xy - s.extra.xy, s.p.xy - s.extra.xy);
        return select(0u, s.alpha, min(a, min(b, c)) >= 0 || max(a, max(b, c)) <= 0);
    }
    if s.kind == 25 {
        let i = u32(s.p.w + delta.y * s.p.z + delta.x);
        return (((masks[i / 4u] >> ((i % 4u) * 8u)) & 255u) * s.alpha) / 255u;
    }
    if s.antialias == 0 { return select(0u, s.alpha, hit(s, delta, 1)); }
    let q = 4 * delta;
    let count = u32(hit(s, q + vec2<i32>(-1, -1), 4))
              + u32(hit(s, q + vec2<i32>( 1, -1), 4))
              + u32(hit(s, q + vec2<i32>(-1,  1), 4))
              + u32(hit(s, q + vec2<i32>( 1,  1), 4));
    return (count * s.alpha + 2u) / 4u;
}

fn rgb(color: u32) -> vec3<u32> {
    return (vec3<u32>(color) >> vec3<u32>(16u, 8u, 0u)) & vec3<u32>(255u);
}

@compute @workgroup_size(8, 8)
fn paint(@builtin(global_invocation_id) tid: vec3<u32>) {
    if any(tid.xy >= scene.size) { return; }
    let xy = vec2<i32>(tid.xy);
    let tile = (tid.y / 16u) * scene.columns + tid.x / 16u;
    var color = rgb(scene.background);
    for (var i = bins[tile]; i < bins[tile+1u]; i++) {
        let s = scene.shapes[bins[i]];
        if any(xy < s.clip.xy) || any(xy >= s.clip.zw) { continue; }
        let a = coverage(s, xy);
        color = (color * (255u - a) + rgb(s.color) * a + vec3<u32>(127u)) / 255u;
    }
    pixels[tid.y * scene.size.x + tid.x] = (color.x << 16u) | (color.y << 8u) | color.z;
}
