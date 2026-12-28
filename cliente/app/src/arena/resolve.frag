// Junta las cuatro muestras de cada punto.
uniform sampler2DMS color, motion, depth;
layout(location = 0) out vec4 light;
layout(location = 1) out vec2 moved;
layout(location = 2) out float far;
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec3 sum = vec3(0);
    float whole = 0.0, near = 2.0;
    for (int i = 0; i < 4; i++) {
        vec3 c = max(texelFetch(color, p, i).rgb, 0.0);
        // Lo muy brillante pesa menos: si no, sus bordes saldrían a escalones.
        float w = 1.0 / (1.0 + max(c.r, max(c.g, c.b)));
        sum += c * w;
        whole += w;
        float d = texelFetch(depth, p, i).r;
        if (d < near) {
            near = d;
            moved = texelFetch(motion, p, i).rg;
        }
    }
    light = vec4(sum / whole, 1.0);
    far = near;
}
