// Draws a photo as its recipe says, in the order the CPU does: the crop
// and straightening, then the tone tables and the colour step, then the
// unsharp mask. Levels keep their fractions until the end, as the CPU's
// 16 bits do, and are rounded once.

struct Plan {
    origin: vec2<f32>,
    across: vec2<f32>,
    down: vec2<f32>,
    // One pixel of the developed picture, as a fraction of it.
    pixel: vec2<f32>,
    saturation: f32,
    warmth: f32,
    finish: u32,
    sharpen: f32,
    spread: f32,
};

@group(0) @binding(0) var<uniform> plan: Plan;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var tables: texture_2d<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    // Where on the developed picture, from its top-left corner.
    @location(0) at: vec2<f32>,
};

// One triangle that covers the whole picture.
@vertex
fn corner(@builtin(vertex_index) index: u32) -> Corner {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Corner;
    out.position = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.at = at;
    return out;
}

fn level(value: vec3<f32>) -> vec3<f32> {
    return clamp(floor(value + 0.5), vec3<f32>(0.0), vec3<f32>(255.0));
}

fn on_photo(at: vec2<f32>) -> vec2<f32> {
    return plan.origin + at.x * plan.across + at.y * plan.down;
}

fn sample(at: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(photo, smooth_sampler, on_photo(at), 0.0);
}

fn within(value: vec3<f32>) -> vec3<f32> {
    return clamp(value, vec3<f32>(0.0), vec3<f32>(255.0));
}

// How much each of four pixels in a row counts towards a point t of the
// way from the second to the third.
fn curve(t: f32) -> vec4<f32> {
    return vec4<f32>(
        t * ((1.0 - 0.5 * t) * t - 0.5),
        t * t * (1.5 * t - 2.5) + 1.0,
        t * ((2.0 - 1.5 * t) * t + 0.5),
        t * t * (0.5 * t - 0.5),
    );
}

// The photo at a point, read along the curves through the sixteen pixels
// round it, in full precision, as the CPU reads it. A point in the middle
// of a pixel, as all are when the photo is not turned, is that pixel.
fn exact(at: vec2<f32>) -> vec3<f32> {
    let last = vec2<i32>(textureDimensions(photo)) - vec2<i32>(1);
    let place = clamp(on_photo(at) * vec2<f32>(last + vec2<i32>(1)) - vec2<f32>(0.5),
        vec2<f32>(0.0), vec2<f32>(last));
    let nearest = round(place);
    if all(abs(place - nearest) < vec2<f32>(0.002)) {
        return textureLoad(photo, vec2<i32>(nearest), 0).rgb;
    }
    let low = vec2<i32>(floor(place));
    let across = curve(fract(place.x));
    let down = curve(fract(place.y));
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        var line = vec3<f32>(0.0);
        for (var x = 0; x < 4; x++) {
            let pixel = clamp(low + vec2<i32>(x - 1, y - 1), vec2<i32>(0), last);
            line += across[x] * textureLoad(photo, pixel, 0).rgb;
        }
        sum += down[y] * line;
    }
    return sum;
}

// The photo under a pixel, in levels: four samples when it is shrunk.
fn photo_levels(at: vec2<f32>) -> vec3<f32> {
    if plan.spread == 0.0 {
        return within(exact(at) * 255.0);
    }
    let q = 0.25 * plan.pixel * plan.spread;
    let sum = sample(at + vec2<f32>(-q.x, -q.y)).rgb + sample(at + vec2<f32>(q.x, -q.y)).rgb
        + sample(at + vec2<f32>(-q.x, q.y)).rgb + sample(at + vec2<f32>(q.x, q.y)).rgb;
    return within(sum * 255.0 / 4.0);
}

// A channel's tone table read at a level, between its two nearest entries.
fn table(value: f32, channel: i32) -> f32 {
    let low = clamp(i32(floor(value)), 0, 254);
    let below = textureLoad(tables, vec2<i32>(low, 0), 0)[channel];
    let above = textureLoad(tables, vec2<i32>(low + 1, 0), 0)[channel];
    return mix(below, above, clamp(value - f32(low), 0.0, 1.0));
}

fn graded(toned: vec3<f32>) -> vec3<f32> {
    let grey = dot(toned, vec3<f32>(0.299, 0.587, 0.114));
    if plan.finish == 1u {
        return within(vec3<f32>(grey));
    }
    if plan.finish == 2u {
        return within(vec3<f32>(grey * 1.07 + 8.0, grey * 0.95 + 2.0, grey * 0.76));
    }
    let mixed = (toned - vec3<f32>(grey)) * plan.saturation + vec3<f32>(grey);
    return within(mixed + vec3<f32>(plan.warmth, 0.0, -plan.warmth));
}

// A pixel of the developed picture before sharpening; taps beyond its
// edge read the edge, as the CPU's blur does.
fn toned(at: vec2<f32>) -> vec3<f32> {
    let inside = clamp(at, 0.5 * plan.pixel, vec2<f32>(1.0) - 0.5 * plan.pixel);
    let v = photo_levels(inside);
    return graded(vec3<f32>(table(v.r, 0), table(v.g, 1), table(v.b, 2)));
}

// A Gaussian of about 1.2 pixels, in 256ths, as the CPU's.
var<private> soft: array<f32, 7> = array<f32, 7>(4.0, 21.0, 60.0, 86.0, 60.0, 21.0, 4.0);

@fragment
fn developed(in: Corner) -> @location(0) vec4<f32> {
    var colour = toned(in.at);
    if plan.sharpen > 0.0 {
        var blur = vec3<f32>(0.0);
        for (var y = 0; y < 7; y++) {
            for (var x = 0; x < 7; x++) {
                let offset = vec2<f32>(f32(x - 3), f32(y - 3)) * plan.pixel;
                blur += soft[x] * soft[y] * toned(in.at + offset);
            }
        }
        colour = colour + (colour - blur / 65536.0) * plan.sharpen;
    }
    let alpha = sample(clamp(in.at, 0.5 * plan.pixel, vec2<f32>(1.0) - 0.5 * plan.pixel)).a;
    return vec4<f32>(level(colour) / 255.0, alpha);
}
