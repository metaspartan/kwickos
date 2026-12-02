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
    for (int i = 0; i < 5; i++) {
        v += a * noise(p);
        p = r * p * 2.02 + 3.7;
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

vec3 stars(vec2 p, float cells, float size, float t, float seed)
{
    vec2 q = p * cells + seed;
    vec2 id = floor(q);
    vec2 f = fract(q) - 0.5;
    float h = hash(id + seed);
    if (h < 0.80)
        return vec3(0.0);
    vec2 o = (vec2(hash(id + 1.3 + seed), hash(id + 2.9 + seed)) - 0.5) * 0.7;
    float r = length(f - o);
    float b = (h - 0.80) / 0.20;
    b = b * b;
    float core = exp(-r * r / (size * size * (0.3 + b)));
    float halo = exp(-r * 9.0) * 0.08 * b;
    float tw = 0.7 + 0.3 * sin(t * (1.0 + h * 3.0) + h * 50.0);
    vec3 tint = mix(vec3(0.75, 0.85, 1.0), vec3(1.0, 0.88, 0.75), hash(id + 4.4 + seed));
    return tint * (core + halo) * tw * (0.4 + 0.6 * b);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);
    vec2 drift = vec2(t * 0.004, t * 0.0015);

    vec2 np = p * 1.3 + m * 0.01 + drift * 0.5;
    vec2 w = vec2(fbm(np + vec2(0.0, t * 0.01)), fbm(np + vec2(5.2, 1.3)));
    float neb = fbm(np * 1.4 + w * 1.6);
    float band = exp(-pow((p.y + 0.35 * p.x - 0.05) * 2.4, 2.0));
    neb = smoothstep(0.35, 0.95, neb) * (0.35 + 0.65 * band);
    vec3 nc1 = mix(acc, vec3(0.45, 0.30, 0.85), 0.45);
    vec3 nc2 = hueShift(nc1, 1.2) * 0.8;
    vec3 nebula = mix(nc1, nc2, smoothstep(0.3, 0.8, w.x)) * neb;
    float dust = smoothstep(0.55, 0.85, fbm(np * 3.0 + 9.0)) * band;

    float k = 0.3 + 0.9 * intensity;
    vec3 s = vec3(0.0);
    s += stars(p + m * 0.006 + drift, 70.0, 0.08, t, 1.0) * 0.45;
    s += stars(p + m * 0.016 + drift * 2.0, 34.0, 0.07, t, 7.0) * 0.8;
    s += stars(p + m * 0.034 + drift * 4.0, 14.0, 0.05, t, 13.0) * 1.3;

    vec3 spaceD = mix(vec3(0.008, 0.010, 0.022), vec3(0.020, 0.018, 0.045), smoothstep(-0.6, 0.6, p.y - p.x * 0.3));
    vec3 colD = spaceD + nebula * 0.55 * k - dust * 0.02 + s * (0.7 + 0.5 * band);
    colD = 1.0 - exp(-colD * 1.5);

    vec3 skyL = mix(vec3(0.99, 0.86, 0.80), vec3(0.36, 0.40, 0.70), smoothstep(-0.55, 0.55, p.y));
    skyL = mix(skyL, vec3(0.20, 0.22, 0.45), smoothstep(0.1, 0.7, p.y) * 0.5);
    vec3 colL = skyL + nebula * 0.12 * k * smoothstep(-0.2, 0.4, p.y) + s * smoothstep(-0.1, 0.45, p.y) * 0.5;

    vec3 col = mix(colL, colD, d);
    col *= 1.0 - mix(0.10, 0.25, d) * smoothstep(0.5, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
