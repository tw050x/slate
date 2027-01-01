// Window size in xy, atlas size in zw.
@group(0) @binding(0) var<uniform> viewport: vec4<f32>;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct Instance {
    @builtin(vertex_index) vertex: u32,
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv_pos: vec2<f32>,
    @location(3) uv_size: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) kind: u32,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) kind: u32,
    // For rounded borders: position within it, its size, its corner radius and its thickness.
    // For fades: position within it, and the length of the fade as the radius.
    @location(3) local: vec2<f32>,
    @location(4) @interpolate(flat) size: vec2<f32>,
    @location(5) @interpolate(flat) radius: f32,
    @location(6) @interpolate(flat) width: f32,
    // 1 for each of the bottom left and right corners that is square.
    @location(7) @interpolate(flat) square: vec2<f32>,
}

@vertex
fn vertex(in: Instance) -> Varying {
    let corner = vec2<f32>(f32(in.vertex & 1u), f32(in.vertex >> 1u));
    let p = (in.pos + corner * in.size) / viewport.xy;
    var out: Varying;
    out.position = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    out.uv = (in.uv_pos + corner * in.uv_size) / viewport.zw;
    out.color = in.color;
    out.kind = in.kind;
    out.local = corner * in.size;
    out.size = in.size;
    out.radius = in.uv_pos.x;
    out.width = in.uv_pos.y;
    out.square = in.uv_size;
    return out;
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(atlas, atlas_sampler, in.uv, 0.0);
    switch in.kind {
        case 0u: { return in.color; }                                   // solid rectangle
        case 1u: { return vec4<f32>(in.color.rgb, in.color.a * texel.a); } // glyph
        case 3u: {                                                         // rounded border
            let half = in.size / 2.0;
            let square = select(in.square.x, in.square.y, in.local.x > half.x);
            let radius = select(in.radius, 0.0, in.local.y > half.y && square > 0.0);
            let q = abs(in.local - half) - half + radius;
            let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
            let outer = clamp(0.5 - distance, 0.0, 1.0);
            let inner = clamp(0.5 - distance - in.width, 0.0, 1.0);
            return vec4<f32>(in.color.rgb, in.color.a * (outer - inner));
        }
        case 4u: {                                                         // fades in from the top
            return vec4<f32>(in.color.rgb, in.color.a * smoothstep(0.0, in.radius, in.local.y));
        }
        default: { return texel; }                                      // emoji
    }
}
