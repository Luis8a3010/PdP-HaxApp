// El cielo, que solo ven las cámaras bajas.
in vec2 uv;
uniform mat4 view;
uniform float time, night;
layout(location = 0) out vec4 light;
layout(location = 1) out vec2 motion;
layout(location = 2) out float depth;

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float clouds(vec2 p) {
    return noise(p) * 0.5 + noise(p * 2.03 + 7.0) * 0.27 + noise(p * 4.1 + 3.0) * 0.15 + noise(p * 8.3) * 0.08;
}

void main() {
    // Hacia dónde mira este punto de la pantalla.
    mat3 rows = mat3(vec3(view[0][0], view[1][0], view[2][0]), vec3(view[0][1], view[1][1], view[2][1]), vec3(view[0][3], view[1][3], view[2][3]));
    vec3 to = normalize(inverse(transpose(rows)) * vec3(uv * 2.0 - 1.0, 1.0));
    float high = max(to.z, 0.0);
    vec2 roof = to.xy / (high + 0.22);
    float cover = clouds(roof * 0.9 + time * 0.004);
    vec3 dark = mix(vec3(0.030, 0.038, 0.075), vec3(0.0035, 0.006, 0.017), sqrt(high));
    dark += vec3(0.105, 0.062, 0.036) * exp(-high * 8.0);
    dark += vec3(0.022, 0.024, 0.036) * smoothstep(0.42, 0.8, cover) * (1.0 - high * 0.5);
    vec2 cell = floor(roof * 46.0), own = fract(roof * 46.0) - 0.5;
    float star = step(0.972, hash(cell)) * smoothstep(0.2, 0.0, length(own - (vec2(hash(cell + 3.0), hash(cell + 9.0)) - 0.5) * 0.6));
    dark += star * (0.35 + 0.65 * hash(cell + 21.0)) * smoothstep(0.05, 0.3, high) * smoothstep(0.62, 0.4, cover) * 0.7;
    vec3 clear = mix(vec3(0.78, 0.9, 1.04), vec3(0.13, 0.29, 0.72), pow(high, 0.55)) * 1.35;
    vec3 sun = normalize(vec3(-2600.0, -2100.0, 4300.0));
    float near = max(dot(to, sun), 0.0);
    clear += vec3(1.0, 0.86, 0.62) * (pow(near, 900.0) * 14.0 + pow(near, 12.0) * 0.35);
    clear = mix(clear, vec3(1.65, 1.66, 1.7) * (0.82 + 0.3 * near), smoothstep(0.46, 0.78, cover) * smoothstep(0.02, 0.2, high) * 0.85);
    light = vec4(mix(clear, dark, night), 1.0);
    motion = vec2(0);
    depth = 1.0;
}
