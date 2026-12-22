// In the place of drawn.wgsl and a style's file, for Comic and Neon, which
// look.wgsl draws by itself.

const STYLED: bool = false;
const LINE: f32 = 1.0;
fn lined() -> bool { return true; }
fn tagged(cell: vec4<u32>) -> vec4<u32> { return cell; }
fn picture(s: Seen, L: vec3<f32>, rd: vec3<f32>, px: vec2<f32>) -> vec3<f32> { return vec3<f32>(0.0); }
fn drawn_over(col: vec3<f32>, id: vec2<i32>, me: vec4<u32>, px: vec2<f32>, l: vec2<f32>, t: f32) -> vec3<f32> { return col; }
fn finished(c: vec3<f32>, px: vec2<f32>) -> vec3<f32> { return c; }
