// The player's ship on the graphics card. The same rules as `picture` in model.rs, a test compares both.

struct Eye {
    // middle of the ship, and from metres to the picture
    frame: vec4f,
    // middle in depth, from metres to depth, what counts as far behind
    deep: vec4f,
    light: vec4f,
    // colours, multiplied with their alpha
    dark: vec4f,
    bright: vec4f,
    ink: vec4f,
}

@group(0) @binding(0) var<uniform> eye: Eye;
// where the eye sees every part: three rows for each
@group(0) @binding(1) var places: texture_2d<f32>;

struct Corner {
    @builtin(position) at: vec4f,
    @location(0) lit: f32,
    @location(1) @interpolate(flat) normal: vec3f,
    @location(2) @interpolate(flat) face: u32,
}

@vertex
fn corner(@builtin(vertex_index) n: u32, @location(0) at: vec3f, @location(1) soft: vec4f, @location(2) flat_: vec4f, @location(3) part: u32) -> Corner {
    let x = textureLoad(places, vec2u(0u, part), 0);
    let y = textureLoad(places, vec2u(1u, part), 0);
    let z = textureLoad(places, vec2u(2u, part), 0);
    let p = vec4f(at, 1.0);
    let seen = vec3f(dot(x, p), dot(y, p), dot(z, p));
    var normal = vec3f(dot(x.xyz, flat_.xyz), dot(y.xyz, flat_.xyz), dot(z.xyz, flat_.xyz));
    // towards the eye, whichever way round the corners are
    if normal.z < 0.0 {
        normal = -normal;
    }
    let way = vec3f(dot(x.xyz, soft.xyz), dot(y.xyz, soft.xyz), dot(z.xyz, soft.xyz));
    let side = select(-1.0, 1.0, dot(way, normal) >= 0.0) / max(length(way), 1e-6);
    var out: Corner;
    out.at = vec4f((seen.xy - eye.frame.xy) * eye.frame.zw, 0.5 - (seen.z - eye.deep.x) * eye.deep.y, 1.0);
    out.lit = 0.12 + 0.88 * max(dot(way, eye.light.xyz) * side, 0.0);
    out.normal = normal / max(length(normal), 1e-6);
    out.face = n / 3u;
    return out;
}

struct Seen {
    // light, normal, whether there is anything
    @location(0) look: vec4f,
    // depth in three bytes, and a number that differs from face to face
    @location(1) deep: vec4f,
}

@fragment
fn surface(c: Corner) -> Seen {
    let d = clamp(c.at.z, 0.0, 1.0) * 16777215.0;
    let high = floor(d / 65536.0);
    let mid = floor((d - high * 65536.0) / 256.0);
    var out: Seen;
    out.look = vec4f(c.lit, c.normal.xy * 0.5 + 0.5, 1.0);
    out.deep = vec4f(high, mid, floor(d - high * 65536.0 - mid * 256.0), f32(c.face % 256u)) / 255.0;
    return out;
}

@group(0) @binding(2) var look: texture_2d<f32>;
@group(0) @binding(3) var deep: texture_2d<f32>;

@vertex
fn whole(@builtin(vertex_index) n: u32) -> @builtin(position) vec4f {
    return vec4f(f32(n & 1u) * 4.0 - 1.0, f32(n >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn normal(look: vec4f) -> vec3f {
    let n = look.yz * 2.0 - 1.0;
    return vec3f(n, sqrt(max(1.0 - dot(n, n), 0.0)));
}

// An edge: the ship ends here, another part lies far behind, or the surface has a sharp fold.
fn edge(a: vec2i, b: vec2i, size: vec2i) -> f32 {
    if b.x >= size.x || b.y >= size.y {
        return 0.0;
    }
    let la = textureLoad(look, a, 0);
    let lb = textureLoad(look, b, 0);
    if la.a == 0.0 && lb.a == 0.0 {
        return 0.0;
    }
    if la.a == 0.0 || lb.a == 0.0 {
        return 1.0;
    }
    let da = textureLoad(deep, a, 0);
    let db = textureLoad(deep, b, 0);
    let fold = dot(normal(la), normal(lb));
    if da.a == db.a && fold > 0.99 {
        return 0.0;
    }
    let bytes = vec3f(65536.0, 256.0, 1.0) * 255.0 / 16777215.0;
    if abs(dot(da.xyz - db.xyz, bytes)) > eye.deep.z {
        return 1.0;
    }
    return clamp((0.72 - fold) * 2.5, 0.0, 0.7);
}

// Four points for one of the picture.
@fragment
fn colours(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(look));
    let first = vec2i(at.xy) * 2;
    var sum = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let p = first + vec2i(k % 2, k / 2);
        let line = max(edge(p, p + vec2i(1, 0), size), edge(p, p + vec2i(0, 1), size));
        let l = textureLoad(look, p, 0);
        let c = mix(eye.dark, eye.bright, l.x) * l.a;
        sum += c * (1.0 - line * eye.ink.a) + eye.ink * line;
    }
    return sum / 4.0;
}
