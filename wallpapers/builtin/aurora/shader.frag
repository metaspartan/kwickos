#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    float intensity;
    float dark;
    vec2 resolution;
    vec2 mouse;
    vec4 accent;
};

float hash(vec2 p)
{
    vec3 q = fract(vec3(p.xyx) * vec3(0.1127, 0.1319, 0.0971));
    q += dot(q, q.yzx + 41.7);
    return fract((q.x + q.y) * q.z);
}

float noise(vec2 p)
{
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p)
{
    float v = 0.0;
    float a = 0.5;
    mat2 r = mat2(0.8, 0.6, -0.6, 0.8);
    for (int i = 0; i < 4; i++) {
        v += a * noise(p);
        p = r * p * 2.03 + 17.1;
        a *= 0.5;
    }
    return v;
}

vec3 hueShift(vec3 c, float a)
{
    vec3 k = vec3(0.57735);
    float ca = cos(a);
    return c * ca + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - ca);
}

vec3 curtain(vec2 p, float t, float seed, float base, vec3 tint, float drift)
{
    float x = p.x + drift;
    float wave = 0.10 * sin(x * 1.25 + t * 0.9 + seed) + 0.05 * sin(x * 2.7 - t * 0.6 + seed * 2.3);
    wave += 0.16 * (fbm(vec2(x * 0.55 + t * 0.25, seed)) - 0.5);
    float d = p.y - base - wave;
    float edge = smoothstep(-0.07, 0.01, d);
    float rise = exp(-max(d, 0.0) * 2.6) * (0.3 + 0.7 * exp(-max(d, 0.0) * 10.0));
    float rays = 0.3 + 0.7 * noise(vec2(x * 46.0 + fbm(vec2(x * 3.0, t * 0.4)) * 7.0, t * 0.35 + seed));
    float fade = smoothstep(1.4, 0.2, abs(x - 0.15 * sin(seed)));
    float g = edge * rise * rays * fade;
    vec3 top = hueShift(tint, 0.9);
    return mix(tint, top, clamp(d * 2.4, 0.0, 1.0)) * g;
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.06;

    vec3 acc = clamp(accent.rgb, 0.0, 1.0);
    vec3 green = vec3(0.16, 0.92, 0.62);
    vec3 tintA = normalize(mix(green, acc, 0.35) + 0.001) * 0.95;
    vec3 tintB = normalize(mix(hueShift(green, 0.7), acc, 0.5) + 0.001) * 0.85;
    vec3 tintC = normalize(mix(hueShift(acc, -0.5), vec3(0.5, 0.3, 0.95), 0.4) + 0.001) * 0.8;

    vec3 skyD = mix(vec3(0.020, 0.040, 0.075), vec3(0.004, 0.008, 0.022), smoothstep(-0.5, 0.5, p.y));
    skyD += vec3(0.02, 0.035, 0.05) * exp(-abs(p.y + 0.42) * 6.0);
    vec3 skyL = mix(vec3(0.98, 0.90, 0.86), vec3(0.42, 0.52, 0.80), smoothstep(-0.45, 0.6, p.y));

    vec3 glow = vec3(0.0);
    glow += curtain(p + m * vec2(0.010, 0.006), t, 1.3, -0.05, tintA, 0.0);
    glow += curtain(p + m * vec2(0.020, 0.010), t * 1.15, 4.7, 0.08, tintB, 0.4) * 0.8;
    glow += curtain(p + m * vec2(0.032, 0.014), t * 0.85, 8.1, -0.18, tintC, -0.5) * 0.6;
    glow *= 0.35 + 0.95 * intensity;

    vec2 sp = p * 140.0 + m * 2.0;
    vec2 cell = floor(sp);
    vec2 f = fract(sp) - 0.5;
    float s = hash(cell);
    float star = step(0.985, s) * smoothstep(0.10, 0.0, length(f - (vec2(hash(cell + 3.1), hash(cell + 7.7)) - 0.5) * 0.6));
    star *= 0.6 + 0.4 * sin(time * 1.5 + s * 60.0);
    star *= smoothstep(-0.35, 0.3, p.y);

    float land = smoothstep(0.004, -0.004, p.y + 0.37 + 0.05 * fbm(vec2(p.x * 2.2 + m.x * 0.05, 3.0)) - 0.02 * sin(p.x * 1.4));

    vec3 colD = skyD + glow + vec3(star) * 0.7;
    colD = mix(colD, vec3(0.006, 0.010, 0.018) + glow * 0.05, land);
    colD = 1.0 - exp(-colD * 1.6);

    vec3 g2 = glow / (1.0 + glow);
    vec3 colL = skyL * (1.0 - 0.45 * dot(g2, vec3(0.333))) + g2 * 0.75;
    colL = mix(colL, mix(vec3(0.34, 0.38, 0.50), skyL, 0.35) + g2 * 0.08, land);

    vec3 col = mix(colL, colD, clamp(dark, 0.0, 1.0));
    float vig = 1.0 - 0.28 * smoothstep(0.45, 1.25, length(p * vec2(0.85, 1.1)));
    col *= vig;
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(col, 1.0) * qt_Opacity;
}
