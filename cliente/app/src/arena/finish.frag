in vec2 uv;
uniform sampler2D light;
uniform float expose, veil;
out vec4 color;
// Curva de cine de Narkowicz (ACES), de dominio público.
vec3 film(vec3 x) { return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
void main() {
    vec3 c = texelFetch(light, ivec2(gl_FragCoord.xy), 0).rgb, glow = vec3(0);
    for (int i = 0; i < 5; i++) glow += textureLod(light, uv, 2.0 + float(i)).rgb;
    c = mix(c, glow / 5.0, 0.07);
    vec2 away = (uv - 0.5) * 1.15;
    c = film(c * expose * (1.0 - dot(away, away) * veil));
    c = max(mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 1.14), 0.0);
    color = vec4(mix(c * 12.92, 1.055 * pow(max(c, vec3(1e-5)), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c)), 1.0);
}
