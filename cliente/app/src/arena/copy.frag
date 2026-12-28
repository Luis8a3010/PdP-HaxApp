in vec2 uv;
uniform sampler2D picture;
uniform float crisp;
out vec4 color;
void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y);
    vec3 c = texture(picture, at).rgb;
    if (crisp > 0.0) {
        // Se dibujó más pequeño: se le devuelve algo de filo.
        vec2 d = 1.0 / vec2(textureSize(picture, 0));
        vec3 around = texture(picture, at + vec2(d.x, 0)).rgb + texture(picture, at - vec2(d.x, 0)).rgb + texture(picture, at + vec2(0, d.y)).rgb + texture(picture, at - vec2(0, d.y)).rgb;
        c = clamp(c + (c - around * 0.25) * crisp, 0.0, 1.0);
    }
    color = vec4(c, 1.0);
}
