// Turns a photo's 16-bit levels, put on the card as they are, into half
// floats the develop shader can blend: for cards that cannot blend 16-bit
// levels themselves.

@group(0) @binding(0) var levels: texture_2d<u32>;

@vertex
fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
}

@fragment
fn widened(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(levels, vec2<i32>(at.xy), 0)) / 65535.0;
}
