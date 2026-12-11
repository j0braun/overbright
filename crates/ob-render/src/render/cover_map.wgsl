// Wet Roads under cover (clone deviation, docs/notes/graphics/reflections.md "Dry under cover"): the cover
// zones near the eye drawn into a top-down map (enh/materials/world/cover_map.rs). R: how much of the rain the
// zones keep off (1 inside a zone, gone FADE outside it), G: the height under which they do. The main view
// reads one texel a pixel (wet_road_world.wgsl `wet_cover`).

// A zone (cover.rs `Cover`).
struct Zone {
    // min x, y, max x, y, grown by the fade
    bounds: vec4<f32>,
    // height, points, strength, 0
    info: vec4<f32>,
    // two points each
    points: array<vec4<f32>, 8>,
};

struct Map {
    // centre x, y (world), size (m), zones
    window: vec4<f32>,
    zones: array<Zone, 64>,
};

@group(0) @binding(0) var<uniform> m: Map;

const FADE: f32 = 5.0;

struct FullOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> FullOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: FullOut;
    o.clip = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    // The map's v runs with world y (wet_cover samples at (p - centre) / size + 0.5).
    o.uv = uv;
    return o;
}

@fragment
fn fs_cover(in: FullOut) -> @location(0) vec4<f32> {
    let p = m.window.xy + (in.uv - 0.5) * m.window.z;
    var cover = 0.0;
    var top = 0.0;
    for (var i = 0u; i < u32(m.window.w); i++) {
        let b = m.zones[i].bounds;
        if any(p < b.xy) || any(p > b.zw) {
            continue;
        }
        let info = m.zones[i].info;
        let n = u32(info.y);
        let l = m.zones[i].points[(n - 1u) / 2u];
        var v1 = select(l.xy, l.zw, (n & 1u) == 0u);
        var inside = false;
        var nearest = 1e9;
        for (var k = 0u; k < n; k++) {
            let q = m.zones[i].points[k / 2u];
            let v0 = select(q.xy, q.zw, (k & 1u) == 1u);
            let e = v1 - v0;
            let w = p - v0;
            let d = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-6), 0.0, 1.0);
            nearest = min(nearest, dot(d, d));
            if (v0.y > p.y) != (v1.y > p.y) && p.x < e.x * (p.y - v0.y) / e.y + v0.x {
                inside = !inside;
            }
            v1 = v0;
        }
        let c = select(1.0 - smoothstep(0.0, FADE, sqrt(nearest)), 1.0, inside) * info.z;
        // The strongest zone's height; of two that cover fully, the higher.
        if c > cover + 1e-4 || (c >= cover - 1e-4 && c > 0.0 && info.x > top) {
            top = info.x;
        }
        cover = max(cover, c);
    }
    return vec4<f32>(cover, top, 0.0, 0.0);
}
