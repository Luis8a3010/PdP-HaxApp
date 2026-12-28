in vec3 place, facing;
in vec4 tint, data, now, old;

layout(location = 0) out vec4 light;
layout(location = 1) out vec2 motion;
layout(location = 2) out float depth;

uniform vec3 eye;
uniform vec2 screen;
uniform float time, night, shade;
uniform mat4 lamps[4];
uniform vec3 lampAt[4];
uniform vec3 lampLight[4];
uniform sampler2DArrayShadow shadows;
uniform sampler2D letters;
uniform vec2 field, bounds;
uniform vec4 inside, around, turf;   // turf: franjas, ancho, textura, esquina
uniform int floorKind;
uniform vec4 discs[48];              // sitio, radio y alto
uniform int discCount;
uniform vec4 kit[3], teams[2];
uniform vec4 own;                    // la ficha: sitio, radio y giro de sus franjas
uniform int kitCount;
uniform float reach;
uniform mat3 spin;
uniform float lit, party, stand;
uniform int taps, casts;             // cuántas veces se mira cada sombra y cuántos focos la hacen
uniform float haze;
// Un muñeco: tres colores de camiseta, pantalón, medias, botas, piel, pelo y número, y luego franjas, giro, dibujo y cifra.
uniform vec4 wear[10];

const float PI = 3.14159265;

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
float clouds(vec2 p) { return noise(p) * 0.55 + noise(p * 2.13 + 7.0) * 0.28 + noise(p * 4.31 + 3.0) * 0.17; }

float ggx(vec3 n, vec3 v, vec3 l, float rough, float base) {
    vec3 h = normalize(v + l);
    float a = rough * rough, a2 = a * a, nh = max(dot(n, h), 0.0), nl = max(dot(n, l), 0.0), nv = max(dot(n, v), 1e-3);
    float d = nh * nh * (a2 - 1.0) + 1.0, k = (rough + 1.0) * (rough + 1.0) / 8.0;
    float g = nl / (nl * (1.0 - k) + k) * nv / (nv * (1.0 - k) + k);
    float f = base + (1.0 - base) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    return a2 / (PI * d * d) * g * f / (4.0 * nv + 1e-3);
}

float seen(int i, vec3 p, vec3 n) {
    if (shade <= 0.0 || i >= casts) return 1.0;
    vec4 q = lamps[i] * vec4(p + n * 0.9, 1.0);
    vec3 s = q.xyz / q.w * 0.5 + 0.5;
    if (any(greaterThan(abs(s.xy - 0.5), vec2(0.5))) || s.z > 1.0) return 1.0;
    float turn = hash(gl_FragCoord.xy) * 6.2832, sum = 0.0;
    mat2 r = mat2(cos(turn), sin(turn), -sin(turn), cos(turn));
    float wide = 1.7 / float(textureSize(shadows, 0).x);
    for (int k = 0; k < taps; k++) {
        float a = float(k) * 2.4, w = sqrt((float(k) + 0.5) / float(taps));
        sum += texture(shadows, vec4(s.xy + r * vec2(cos(a), sin(a)) * w * wide, float(i), s.z - 0.00025));
    }
    return mix(1.0, sum / float(taps), shade);
}

// La luz que falta donde dos cosas se tocan.
float contact(vec3 p, vec3 n) {
    if (n.z < 0.5) return mix(0.55, 1.0, smoothstep(0.0, 9.0, p.z));
    float open = 1.0;
    for (int i = 0; i < discCount; i++) {
        float far = length(p.xy - discs[i].xy) - discs[i].z;
        if (far > -0.5 && p.z < discs[i].w * 0.5) open *= 1.0 - 0.55 * exp(-max(far, 0.0) / (discs[i].w * 0.42));
    }
    return open;
}

// Lo más que puede brillar un reflejo. En el suelo, poco: el foco no debe tapar el juego.
float glare = 1e3;

vec3 lamp(vec3 p, vec3 n, vec3 albedo, float rough, float base, float round) {
    vec3 v = normalize(eye - p), sum = vec3(0);
    // De noche los focos apuntan al campo: la grada queda en penumbra.
    vec2 off = abs(p.xy) - bounds;
    float pitch = mix(1.0, mix(1.0, stand, smoothstep(-6.0, 150.0, max(off.x, off.y))), night);
    for (int i = 0; i < 4; i++) {
        if (lampLight[i].r <= 0.0) continue;
        vec3 to = lampAt[i] - p, l = normalize(to);
        float nl = (dot(n, l) + round) / (1.0 + round);
        if (nl <= 0.0) continue;
        float shine = ggx(n, v, l, rough, base) * step(0.0, dot(n, l));
        sum += (albedo / PI * nl + shine / (1.0 + shine / glare)) * lampLight[i] * pitch * min(reach / length(to), 1.8) * seen(i, p, n);
    }
    vec3 sky = mix(vec3(0.62, 0.78, 1.05) * 1.25, vec3(0.13, 0.17, 0.3) * 0.62, night);
    vec3 low = mix(vec3(0.22, 0.26, 0.16), vec3(0.05, 0.06, 0.05), night);
    float open = contact(p, n);
    sum += albedo * mix(low, sky, n.z * 0.5 + 0.5) * open;
    float edge = base + (1.0 - rough) * 0.35 * pow(1.0 - max(dot(n, v), 0.0), 4.0);
    return sum + sky * edge * open * 0.8;
}

// Se pinta una brizna: su color sale entero del sitio donde nace.
bool leaf = false;

float lane(vec2 p) {
    float cut = leaf ? 0.02 : max(fwidth(p.x) / turf.y, 0.02);
    float s = p.x / turf.y;
    return smoothstep(-cut, cut, sin(s * PI) * 0.32);
}

vec3 court(inout vec3 n, out float rough, out float base) {
    vec2 p = place.xy, q = abs(p) - (field - turf.w);
    float out_ = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - turf.w;
    float in_ = smoothstep(0.7, -0.7, out_);
    vec3 color = mix(around.rgb, inside.rgb, in_);
    float fine = leaf ? 0.0 : clamp(1.4 - fwidth(p.x) * 0.7, 0.0, 1.0);
    if (floorKind == 1) {
        float wide = clouds(p * 0.011), mid = clouds(p * 0.07 + 11.0);
        // Las briznas, tumbadas hacia un lado o hacia otro según la franja.
        float way = lane(p) * 2.0 - 1.0;
        float blade = noise(p * vec2(1.9, 0.62) + 3.0), tip = noise(p * vec2(3.3, 1.2) + 40.0);
        color = mix(vec3(dot(color, vec3(0.3, 0.6, 0.1))), color, 0.84);
        color *= mix(0.86, 1.14, wide) * mix(0.9, 1.1, mid);
        color *= 1.0 + way * 0.26 * turf.x * in_;
        color = mix(color, color * vec3(1.22, 1.08, 0.62), smoothstep(0.56, 0.8, mid) * 0.38 * turf.z);
        color *= mix(1.0, mix(0.48, 1.42, blade * 0.62 + tip * 0.38), turf.z * fine);
        // Gastado donde más se pisa: el centro y las áreas.
        float used = exp(-length(p / vec2(field.y * 0.16, field.y * 0.16)) * 1.3);
        used += exp(-length((abs(p) - vec2(field.x - 16.0, 0)) / vec2(26.0, field.y * 0.22)) * 1.1);
        used *= smoothstep(0.38, 0.72, clouds(p * 0.12 + 5.0)) * in_ * turf.z;
        color = mix(color, vec3(0.13, 0.095, 0.05) * (0.7 + blade * 0.6), clamp(used * 0.75, 0.0, 0.7));
        vec2 slope = (vec2(noise(p * 2.3 + 9.0), noise(p * 2.3 + 90.0)) - 0.5) * 1.1 * fine + (vec2(clouds(p * 0.05), clouds(p * 0.05 + 50.0)) - 0.5) * 0.22;
        n = normalize(vec3(slope * turf.z + vec2(0.0, way * 0.13 * turf.x), 1.0));
        rough = 0.62;
        base = 0.035;
    } else {
        // Pista barnizada o hielo: lisa y con brillo.
        float plank = floorKind == 2 ? 0.5 : hash(floor(vec2(p.x / 46.0 + hash(vec2(floor(p.y / 6.0), 1.0)) * 9.0, p.y / 6.0)));
        float grain = noise(p * vec2(0.09, 1.7));
        color *= mix(1.0, (0.88 + plank * 0.2) * (0.93 + grain * 0.14), turf.z);
        n = normalize(vec3((vec2(clouds(p * 0.03), clouds(p * 0.03 + 30.0)) - 0.5) * 0.05, 1.0));
        rough = floorKind == 2 ? 0.32 : 0.42 + grain * 0.06;
        base = 0.045;
    }
    // Alrededor de la zona de juego, la pista del estadio.
    vec2 beyond = abs(p) - bounds;
    float track = smoothstep(-1.0, 1.0, max(beyond.x, beyond.y));
    color = mix(color, vec3(0.055, 0.058, 0.065) * (0.8 + 0.4 * clouds(p * 0.2)), track);
    rough = mix(rough, 0.8, track);
    n = normalize(mix(n, vec3(0, 0, 1), track));
    return color;
}

vec3 ball(vec3 n) {
    vec3 at = transpose(spin) * n;
    const float G = 1.618034;
    float one = -1.0, two = -1.0, hex = 0.0;
    // Doce parches oscuros y veinte claros; la costura va donde dos quedan igual de cerca.
    vec3 five[3] = vec3[3](vec3(0, 1, G), vec3(1, G, 0), vec3(G, 0, 1));
    vec3 six[4] = vec3[4](vec3(1, 1, 1), vec3(0, G, 1.0 / G), vec3(1.0 / G, 0, G), vec3(G, 1.0 / G, 0));
    for (int i = 0; i < 7; i++) {
        vec3 m = i < 3 ? normalize(five[i]) : normalize(six[i - 3]);
        for (int k = 0; k < 8; k++) {
            vec3 s = vec3((k & 1) == 0 ? 1.0 : -1.0, (k & 2) == 0 ? 1.0 : -1.0, (k & 4) == 0 ? 1.0 : -1.0);
            if ((m.x < 1e-4 && s.x < 0.0) || (m.y < 1e-4 && s.y < 0.0) || (m.z < 1e-4 && s.z < 0.0)) continue;
            float d = dot(at, m * s) + (i < 3 ? 0.0 : -0.012);
            if (d > one) { two = one; one = d; hex = i < 3 ? 0.0 : 1.0; } else if (d > two) two = d;
        }
    }
    float soft = clamp(fwidth(one - two) * 1.2, 0.004, 0.05);
    float seam = smoothstep(0.006, 0.006 + soft, one - two);
    vec3 dark = dot(kit[0].rgb, vec3(0.33)) > 0.12 ? vec3(0.018, 0.02, 0.026) : vec3(0.75);
    return mix(dark * 0.6, hex > 0.5 ? kit[0].rgb : dark, seam);
}

vec3 board() {
    // Una pantalla de puntos de luz. El texto corre despacio.
    vec2 grid = data.xy / 1.25;
    vec2 cell = floor(grid);
    float fine = clamp(1.6 - fwidth(grid.x), 0.0, 1.0);
    float dotted = mix(0.62, smoothstep(0.62, 0.3, length(fract(grid) - 0.5)), fine);
    vec2 size = vec2(textureSize(letters, 0));
    float x = mod(cell.x + floor(time * 14.0) * (data.w == 1.0 ? -1.0 : 1.0), size.x);
    float y = 10.5 - cell.y;
    float on = y >= 0.0 && y < 7.0 ? texelFetch(letters, ivec2(int(x), int(y)), 0).r : 0.0;
    float half_ = smoothstep(-60.0, 60.0, place.x);
    vec3 team = mix(teams[0].rgb, teams[1].rgb, half_);
    float wave = 0.5 + 0.5 * sin(place.x * 0.012 + place.y * 0.012 + time * 0.6);
    vec3 back = mix(team * 0.16, team * 0.5, wave * smoothstep(12.0, 0.0, cell.y));
    vec3 gold = mix(vec3(1.0), vec3(1.0, 0.72, 0.2), step(0.5, party) * (0.5 + 0.5 * sin(time * 16.0)));
    return mix(back, gold * 1.5, on) * dotted * mix(1.4, 2.3, night);
}

// Tuerce la luz como si la superficie tuviera ese relieve.
vec3 bump(vec3 n, float h) {
    vec3 dx = dFdx(place), dy = dFdy(place), a = cross(dy, n), b = cross(n, dx);
    float det = dot(dx, a);
    return normalize(abs(det) * n - sign(det) * (dFdx(h) * a + dFdy(h) * b));
}

float stroke(vec2 p, vec2 a, vec2 b) {
    vec2 d = b - a, q = p - a;
    return length(q - d * clamp(dot(q, d) / dot(d, d), 0.0, 1.0));
}

// Lo lejos que queda una cifra de camiseta. Mide 1 de ancho y 2 de alto, con el centro en el cero.
float figure(vec2 p, int n) {
    const int on[10] = int[10](0x77, 0x24, 0x5d, 0x6d, 0x2e, 0x6b, 0x7b, 0x25, 0x7f, 0x6f);
    if (n == 1) return min(stroke(p, vec2(0.08, -0.92), vec2(0.08, 0.92)), stroke(p, vec2(0.08, 0.92), vec2(-0.26, 0.62)));
    if (n == 7) return min(stroke(p, vec2(-0.46, 0.92), vec2(0.46, 0.92)), stroke(p, vec2(0.46, 0.92), vec2(-0.1, -0.92)));
    vec2 k[6] = vec2[6](vec2(-0.46, 0.92), vec2(0.46, 0.92), vec2(-0.46, 0.0), vec2(0.46, 0.0), vec2(-0.46, -0.92), vec2(0.46, -0.92));
    int bits = on[n];
    float far = 9.0;
    if ((bits & 1) != 0) far = min(far, stroke(p, k[0], k[1]));
    if ((bits & 2) != 0) far = min(far, stroke(p, k[0], k[2]));
    if ((bits & 4) != 0) far = min(far, stroke(p, k[1], k[3]));
    if ((bits & 8) != 0) far = min(far, stroke(p, k[2], k[3]));
    if ((bits & 16) != 0) far = min(far, stroke(p, k[2], k[4]));
    if ((bits & 32) != 0) far = min(far, stroke(p, k[3], k[5]));
    if ((bits & 64) != 0) far = min(far, stroke(p, k[4], k[5]));
    return far;
}

float number(vec2 p, int n) {
    if (n < 10) return figure(p, n);
    return min(figure(p + vec2(0.76, 0.0), n / 10), figure(p - vec2(0.76, 0.0), n % 10));
}

// La tela de la camiseta: `p` va de -1 a 1 a lo ancho y a lo alto, y `y` crece hacia abajo.
vec3 shirt(vec2 p) {
    int kind = int(wear[9].z + 0.5);
    vec3 a = wear[0].rgb, b = wear[1].rgb;
    if (kind == 0) {
        float across = dot(p, vec2(cos(wear[9].y), sin(wear[9].y)));
        int many = int(wear[9].x + 0.5);
        return wear[clamp(int((across * 0.5 + 0.5) * float(many)), 0, max(many - 1, 0))].rgb;
    }
    float on = 0.0;
    if (kind == 1) on = step(0.5, fract((p.x + 1.0) * 1.75 + 0.25));
    else if (kind == 2) on = step(abs(p.x - p.y) , 0.42);
    else if (kind == 3) on = step(0.0, p.x);
    else if (kind == 4) on = step(abs(p.y + 0.1), 0.34);
    else if (kind == 5) on = step(0.5, fract(p.y * 2.2 + 0.1));
    else if (kind == 6) on = step(0.0, p.x * p.y);
    else if (kind == 7) on = step(0.5, fract((p.y + abs(p.x) * 0.7) * 1.6));
    else if (kind == 8) on = step(p.y + abs(p.x) * 0.9, -0.28);
    else if (kind == 9) return mix(a, b, smoothstep(0.35, 0.68, clouds(p * 3.2 + 9.0)));
    else on = step(0.86, abs(p.y));
    return mix(a, b, on);
}

vec3 body(inout vec3 n, vec3 v, out float rough, out float round_) {
    int part = int(data.w + 0.5);
    float x = data.x, z = data.y, y = tint.z, back = -tint.x, inner = tint.y;
    vec3 color = wear[6].rgb;
    rough = 0.72;
    round_ = 0.28;
    if (part == 0 || part == 8) {
        vec2 p = part == 0 ? vec2(x / 5.6, (32.0 - z) / 9.0) : vec2(sign(x) * 0.96, (32.0 - z) / 9.0);
        color = shirt(p);
        // El vivo del cuello, el del bajo y el de la manga.
        vec3 trim = int(wear[9].z + 0.5) == 0 ? wear[3].rgb : wear[1].rgb;
        float edge = part == 0 ? max(step(39.6, z), step(z, 23.2)) : step(z, 33.1);
        color = mix(color, trim, edge * 0.85);
        int own = int(wear[9].w);
        if (part == 0 && own >= 0) {
            float soft = max(fwidth(x) * 0.6, 0.03);
            // Grande en la espalda y pequeño en el pecho.
            vec2 q = back > 0.0 ? vec2(x, z - 33.2) / 2.75 : vec2(-x - 1.9, z - 35.4) / 0.95;
            float scale = back > 0.0 ? 2.75 : 0.95;
            float far = abs(back) > 0.25 ? number(q, own) : 9.0;
            vec3 rim = dot(wear[8].rgb, vec3(0.33)) > 0.2 ? vec3(0.02) : vec3(0.85);
            color = mix(color, rim, smoothstep(soft, -soft, (far - 0.30) * scale) * 0.75);
            color = mix(color, wear[8].rgb, smoothstep(soft, -soft, (far - 0.19) * scale));
        }
        // Las arrugas de la tela.
        float fold = noise(vec2(x * 0.55 + z * 0.35, z * 0.9 - x * 0.2)) * 0.8 + noise(vec2(x * 1.3 - z * 0.5, z * 0.4 + y)) * 0.5;
        n = bump(n, fold * 0.42);
        rough = 0.8;
    } else if (part == 1) {
        color = wear[3].rgb;
        float side = smoothstep(4.6, 4.9, abs(x)) * step(abs(y), 0.8);
        color = mix(color, wear[0].rgb, max(side, step(z, 16.2)) * 0.8);
        n = bump(n, noise(vec2(x * 0.9, z * 0.5 + y * 0.4)) * 0.5);
        rough = 0.82;
    } else if (part == 2) {
        color = mix(wear[4].rgb, wear[0].rgb, step(8.7, z) * step(z, 9.7));
        n = bump(n, sin(z * 9.0) * 0.012);
        rough = 0.9;
    } else if (part == 4) {
        color = wear[7].rgb * (0.7 + 0.6 * noise(vec2(atan(y, x) * 14.0, z * 1.4)));
        rough = 0.74;
        round_ = 0.4;
    } else if (part == 5) {
        color = mix(wear[5].rgb, vec3(0.03), step(z, 0.42));
        color = mix(color, vec3(0.85), step(abs(y - 1.6), 0.25) * step(1.0, z) * 0.9);
        rough = 0.28;
        round_ = 0.0;
    } else if (part == 6) {
        color = vec3(0.72);
        rough = 0.2;
    } else if (part == 7) {
        color = vec3(0.022, 0.014, 0.01);
        rough = 0.12;
    } else if (part == 9) {
        color *= vec3(0.82, 0.52, 0.5);
        rough = 0.45;
    } else {
        // La piel deja pasar algo de luz, y brilla un poco.
        color *= mix(vec3(1.0), vec3(1.08, 0.9, 0.86), noise(vec2(x * 1.7, z * 1.7)) * 0.5);
        rough = 0.52;
        round_ = 0.42;
    }
    return color * inner;
}

void main() {
    vec3 n = normalize(facing), v = normalize(eye - place), albedo = tint.rgb, extraLight = vec3(0);
    int matter = int(data.z + 0.5);
    if (dot(n, v) < 0.0) n = -n;
    float rough = 0.55, base = 0.04, round_ = 0.0;
    if (matter == 0) {
        albedo = court(n, rough, base);
        glare = 0.06;
    } else if (matter == 1) {
        // Cal sobre la hierba: se ve a trozos.
        float worn = floorKind == 1 ? smoothstep(0.12, 0.5, noise(place.xy * vec2(1.6, 0.8)) + 0.22) : 1.0;
        float side = 1.0 - smoothstep(0.72, 1.0, abs(data.y));
        float have = mix(1.0, worn, turf.z * 0.6) * mix(1.0, side, floorKind == 1 ? 0.7 : 0.25);
        if (have < 0.35 && hash(floor(place.xy * 2.0)) > have * 2.4) discard;
        albedo *= 0.78 + 0.22 * noise(place.xy * 1.3);
        rough = floorKind == 1 ? 0.85 : 0.4;
    } else if (matter == 2 && kitCount > 0) {
        // Una ficha: canto, borde y cara con los colores del equipo.
        vec2 p = (place.xy - own.xy) / own.z;
        float across = dot(p, vec2(cos(own.w), sin(own.w)));
        int part = clamp(int((across * 0.5 + 0.5) * float(kitCount)), 0, kitCount - 1);
        vec3 cloth = kit[part].rgb;
        float far = length(p);
        if (data.x < 0.5) {
            albedo = kit[0].rgb * 0.55;
            // El canto lleva un dibujo para agarrarlo.
            float angle = atan(p.y, p.x) * 40.0;
            n = normalize(n + vec3(-p.y, p.x, 0.0) * 0.28 * cos(angle) * clamp(1.5 - fwidth(angle), 0.0, 1.0));
            rough = 0.38;
        } else {
            float rim = smoothstep(0.835, 0.85, far);
            albedo = mix(cloth, vec3(0.03, 0.032, 0.04), rim);
            rough = mix(0.62, 0.26, rim);
            base = mix(0.04, 0.1, rim);
            extraLight = vec3(1.0) * lit * rim * 2.6;
        }
    } else if (matter == 2) {
        rough = 0.34;
    } else if (matter == 3) {
        rough = 0.32;
        base = 0.45;
        albedo *= 0.5;
    } else if (matter == 4) {
        light = vec4(board(), 1.0);
    } else if (matter == 5) {
        albedo = ball(n);
        rough = 0.28;
    } else if (matter == 6) {
        albedo *= 0.8 + 0.4 * clouds(place.xy * 0.09 + place.z * 0.1);
        rough = 0.9;
    } else if (matter == 8) {
        rough = 0.8;
        round_ = 0.5;
    } else if (matter == 9) {
        float who = fract(tint.a * 7.31);
        vec3 skin = mix(vec3(0.62, 0.36, 0.23), vec3(0.17, 0.075, 0.035), who * who);
        vec3 hair = who > 0.7 ? vec3(0.12, 0.06, 0.02) : vec3(0.015);
        albedo = data.x > 1.5 ? mix(skin, hair, smoothstep(0.1, 0.35, n.z)) : data.x > 0.5 ? tint.rgb : vec3(0.03, 0.04, 0.07);
        rough = 0.85;
        round_ = 0.35;
        // De vez en cuando, la foto de alguien.
        if (data.x > 1.5 && hash(vec2(who * 913.0 + tint.a * 77.0, floor(time * 7.0))) > 0.9988) extraLight = vec3(9.0) * night;
    } else if (matter == 12) {
        // Asientos de plástico, uno junto a otro, con sus pasillos de escaleras.
        float fine = clamp(1.5 - fwidth(data.x) * 0.45, 0.0, 1.0);
        vec2 cell = vec2(fract(data.x / 7.0), data.y);
        float aisle = step(fract(data.x / 118.0), 0.11);
        float gap = mix(1.0, smoothstep(0.02, 0.12, cell.x) * smoothstep(0.98, 0.88, cell.x) * 0.75 + 0.25, fine);
        float seat = data.w > 0.5 ? smoothstep(0.0, 0.8, cell.y - 5.0) : smoothstep(0.0, 0.8, cell.y - 1.0);
        albedo = mix(vec3(0.17, 0.175, 0.19), albedo * gap * (0.85 + 0.3 * hash(vec2(floor(data.x / 7.0), place.z))), mix(0.7, seat, fine));
        if (aisle > 0.5) albedo = vec3(0.24, 0.245, 0.25) * (data.w > 0.5 ? 1.0 : 0.7);
        rough = 0.5;
    } else if (matter == 13) {
        // Palcos: cristales con luz dentro.
        vec2 p = vec2(fract(data.x / 34.0), data.y);
        float glass = step(0.06, p.x) * step(p.x, 0.94) * step(4.0, p.y) * step(p.y, 15.0 + step(17.5, p.y) * 9.0) ;
        float room = hash(vec2(floor(data.x / 34.0), floor(place.z * 0.03) + 3.0));
        vec3 warm = mix(vec3(1.0, 0.72, 0.42), vec3(0.75, 0.85, 1.0), step(0.75, room));
        extraLight = warm * glass * (0.25 + room) * mix(0.25, 1.15, night);
        albedo = mix(albedo, vec3(0.02), glass);
        rough = mix(0.6, 0.15, glass);
    } else if (matter == 14) {
        if (data.w > 1.5) {
            // Láminas de acero, con una línea de luz entre algunas.
            float blade = fract(data.y / 16.0);
            n = normalize(n + vec3(0.0, 0.0, (blade - 0.5) * 1.5));
            albedo *= 0.55 + 0.45 * smoothstep(0.0, 0.2, blade);
            extraLight = vec3(0.5, 0.62, 1.0) * step(0.93, blade) * night * 1.6;
            rough = 0.3; base = 0.4;
        } else if (data.w > 0.5) {
            // Rombos de plástico iluminados por dentro.
            vec2 q = vec2(data.x / 52.0, data.y / 52.0);
            vec2 d = abs(fract(vec2(q.x + q.y, q.x - q.y)) - 0.5);
            float edge = max(d.x, d.y);
            float swell = 1.0 - edge * edge * 3.2;
            extraLight = albedo * swell * mix(0.35, 2.1, night) * step(edge, 0.475);
            albedo = mix(vec3(0.7), albedo, 0.4) * swell;
            rough = 0.35;
        } else {
            // Pilares y, entre ellos, los huecos de los pasillos.
            float pillar = smoothstep(0.3, 0.33, abs(fract(data.x / 44.0) - 0.5));
            float floor_ = step(0.74, fract(data.y / 46.0));
            float open = (1.0 - pillar) * (1.0 - floor_);
            extraLight = vec3(1.0, 0.75, 0.45) * open * 0.16 * night;
            albedo *= mix(1.0, 0.25, open);
            rough = 0.85;
        }
    } else if (matter == 15) {
        float sheet = fract(data.x / 26.0);
        albedo *= 0.86 + 0.14 * smoothstep(0.0, 0.08, sheet) * smoothstep(1.0, 0.92, sheet);
        rough = 0.45;
        // Por debajo le llega la luz del campo.
        if (facing.z < 0.0) extraLight = albedo * mix(0.1, 0.16, night);
        else extraLight = albedo * 0.05 * night;
    } else if (matter == 17) {
        albedo = body(n, v, rough, round_);
        // Un borde de luz que lo separa del fondo.
        extraLight = (albedo * 0.5 + 0.03) * pow(1.0 - max(dot(n, v), 0.0), 3.0) * mix(0.55, 0.32, night) * smoothstep(4.0, 24.0, place.z);
    } else if (matter == 18) {
        vec3 up = n;
        leaf = true;
        n = normalize(facing);
        // De lejos se confunde con el suelo; de cerca, la punta es más clara que el pie.
        float near = 1.0 - smoothstep(120.0, 430.0, length(eye - place));
        albedo = court(up, rough, base) * mix(1.0, mix(0.6, 1.42, data.x) * (0.8 + data.y * 0.4), near);
        n = normalize(mix(up, n, 0.5));
        rough = 0.7;
        glare = 0.05;
    } else if (matter == 10) {
        light = vec4(mix(vec3(0.5), vec3(15.0, 13.8, 11.6), night), 1.0);
    } else if (matter == 11) {
        light = vec4(tint.rgb * tint.a, tint.a);
    }
    else if (matter == 16) light = vec4(tint.rgb * mix(0.35, 1.0, night), 1.0);
    if (matter != 4 && matter != 10 && matter != 11 && matter != 16) light = vec4(lamp(place, n, albedo, rough, base, round_) + extraLight, 1.0);
    if (haze > 0.0 && matter != 11) {
        float far = length(eye - place) / 5200.0;
        light.rgb = mix(light.rgb, mix(vec3(0.72, 0.84, 1.0), vec3(0.055, 0.047, 0.05), night), haze * (1.0 - exp(-far * far)));
    }
    motion = (old.xy / old.w - now.xy / now.w) * 0.5 * screen;
    depth = gl_FragCoord.z;
}
