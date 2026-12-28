layout(location = 0) in vec3 at;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 color;
layout(location = 3) in vec4 extra;
layout(location = 4) in vec4 seat;
layout(location = 5) in vec4 dress;

uniform mat4 view, before, model, past;
uniform float time;
uniform vec2 cheer;
uniform int crowd, rig, grass;
uniform vec4 bones[39], boned[39];   // cada hueso, por filas: ahora y en la imagen anterior
uniform vec4 lawn;                   // el centro, cuántas briznas por lado y cuánto separan
uniform vec2 bounds;

out vec3 place, facing;
out vec4 tint, data, now, old;

// Lo que se levanta alguien del público en cada momento.
float jump(float when, float since) {
    float side = floor(dress.w), own = fract(dress.w) * 6.2832;
    float calm = max(sin(when * (1.1 + own * 0.1) + own * 7.0), 0.0) * 0.35;
    float party = side == cheer.y ? smoothstep(3.0, 2.0, since) : 0.0;
    return calm + party * abs(sin(when * 7.0 + own)) * 6.0;
}

float chance(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

vec3 bend(vec4 a, vec4 b, vec4 c, vec4 p) { return vec3(dot(a, p), dot(b, p), dot(c, p)); }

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
    } else if (rig == 1) {
        int i = int(color.x + 0.5) * 3, j = int(color.y + 0.5) * 3;
        vec4 h = vec4(at, 1.0);
        vec4 x = mix(bones[i], bones[j], color.z), y = mix(bones[i + 1], bones[j + 1], color.z), z = mix(bones[i + 2], bones[j + 2], color.z);
        a = bend(x, y, z, h);
        n = bend(x, y, z, vec4(normal, 0.0));
        b = bend(mix(boned[i], boned[j], color.z), mix(boned[i + 1], boned[j + 1], color.z), mix(boned[i + 2], boned[j + 2], color.z), h);
        // Al color le llega cómo es el cuerpo de pie: ahí se dibuja la ropa.
        tint = vec4(normal.y, color.w, at.y, 0.0);
        data = vec4(at.x, at.z, 17.0, extra.w);
    } else if (grass == 1) {
        int side = int(lawn.z);
        vec2 cell = floor(lawn.xy / lawn.w) + vec2(gl_InstanceID % side, gl_InstanceID / side) - lawn.z * 0.5;
        vec2 root = (cell + vec2(chance(cell), chance(cell + 71.0))) * lawn.w;
        float turn = chance(cell + 17.0) * 6.2832, own = chance(cell + 37.0);
        vec2 way = vec2(cos(turn), sin(turn)), off = abs(root - lawn.xy) / (lawn.z * lawn.w);
        // Hacia el borde se acorta, para que no se vea dónde acaba.
        float tall = (1.5 + own * 1.3) * (1.0 - smoothstep(0.3, 0.5, max(off.x, off.y)));
        if (any(greaterThan(abs(root), bounds))) tall = 0.0;
        float tip = float(gl_VertexID == 2);
        float wind = sin(time * 1.7 + root.x * 0.02 + root.y * 0.03) * 0.25;
        vec2 lean = vec2(-way.y, way.x) * (own - 0.3) * 1.1 + vec2(wind, 0.0);
        a = vec3(root + way * (gl_VertexID == 0 ? -0.34 : 0.34) * (1.0 - tip) + lean * tip, tall * tip);
        if (tall <= 0.0) a = vec3(root, -5.0);
        b = a;
        n = normalize(vec3(-way.y * 0.3, way.x * 0.3, 1.0));
        tint = vec4(1.0);
        data = vec4(tip, own, 18.0, 0.0);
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
