layout(location = 0) in vec3 at;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 color;
layout(location = 3) in vec4 extra;
layout(location = 4) in vec4 seat;
layout(location = 5) in vec4 dress;

uniform mat4 view, before, model, past;
uniform float time;
uniform vec2 cheer;
uniform int crowd;

out vec3 place, facing;
out vec4 tint, data, now, old;

// Lo que se levanta alguien del público en cada momento.
float jump(float when, float since) {
    float side = floor(dress.w), own = fract(dress.w) * 6.2832;
    float calm = max(sin(when * (1.1 + own * 0.1) + own * 7.0), 0.0) * 0.35;
    float party = side == cheer.y ? smoothstep(3.0, 2.0, since) : 0.0;
    return calm + party * abs(sin(when * 7.0 + own)) * 6.0;
}

void main() {
    vec3 a = at, b = at, n = normal;
    tint = color;
    data = extra;
    if (crowd == 1) {
        mat2 turn = mat2(cos(seat.w), sin(seat.w), -sin(seat.w), cos(seat.w));
        a.xy = turn * a.xy + seat.xy;
        n.xy = turn * n.xy;
        b = a;
        a.z += seat.z + (extra.x > 0.0 ? jump(time, cheer.x) : 0.0);
        b.z += seat.z + (extra.x > 0.0 ? jump(time - 0.0083, cheer.x - 0.0083) : 0.0);
        tint = dress;
    } else if (extra.z == 8.0) {
        // La tela ondea más cuanto más lejos del palo.
        float wave = extra.x * 3.5;
        a.y += sin(time * 5.0 + extra.w * 9.0 - extra.x * 4.5) * wave;
        b.y += sin((time - 0.0083) * 5.0 + extra.w * 9.0 - extra.x * 4.5) * wave;
        n = normalize(vec3(-cos(time * 5.0 + extra.w * 9.0 - extra.x * 4.5) * 0.7, 1.0, 0.0));
    }
    vec4 world = model * vec4(a, 1.0);
    // Las escalas no son iguales en alto y en ancho: la normal va con la inversa.
    vec3 long2 = vec3(dot(model[0].xyz, model[0].xyz), dot(model[1].xyz, model[1].xyz), dot(model[2].xyz, model[2].xyz));
    facing = normalize(mat3(model) * (n / max(long2, vec3(1e-6))));
    place = world.xyz;
    now = view * world;
    old = before * (past * vec4(b, 1.0));
    gl_Position = now;
}
