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

vec3 hueShift(vec3 c, float a)
{
    vec3 k = vec3(0.57735);
    float ca = cos(a);
    return c * ca + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - ca);
}

vec3 tone(vec3 c, float lum, float sat)
{
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    vec3 g = mix(vec3(l), c, sat);
    return clamp(g * (lum / max(l, 0.02)), 0.0, 1.0);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.045;

    vec2 w = p;
    w += 0.22 * vec2(noise(p * 1.3 + vec2(t, -t * 0.7)) - 0.5, noise(p * 1.3 + vec2(-t * 0.8, t) + 9.0) - 0.5);
    w += 0.06 * vec2(sin(p.y * 3.1 + t * 2.0), cos(p.x * 2.7 - t * 1.6));
    w += m * vec2(-0.035, 0.025);

    vec3 acc = clamp(accent.rgb, 0.0, 1.0);
    float sat = 0.55 + 0.5 * intensity;
    float d = clamp(dark, 0.0, 1.0);

    vec3 c0 = acc;
    vec3 c1 = hueShift(acc, 0.55);
    vec3 c2 = hueShift(acc, -0.45);
    vec3 c3 = hueShift(acc, 0.25);
    vec3 c4 = hueShift(acc, 1.05);

    vec3 l0 = mix(tone(c0, 0.34, sat * 1.15), tone(c0, 0.62, sat * 0.85), 1.0 - d);
    vec3 l1 = mix(tone(c1, 0.16, sat * 1.1), tone(c1, 0.80, sat * 0.55), 1.0 - d);
    vec3 l2 = mix(tone(c2, 0.26, sat * 1.1), tone(c2, 0.72, sat * 0.7), 1.0 - d);
    vec3 l3 = mix(tone(c3, 0.12, sat * 0.9), tone(c3, 0.95, sat * 0.25), 1.0 - d);
    vec3 l4 = mix(tone(c4, 0.20, sat), tone(c4, 0.85, sat * 0.45), 1.0 - d);

    vec2 q0 = vec2(-0.55 * asp * 0.5 + 0.25 * sin(t * 1.10), 0.25 + 0.18 * cos(t * 0.90));
    vec2 q1 = vec2(0.45 * asp * 0.5 + 0.22 * cos(t * 0.80 + 1.0), 0.30 + 0.15 * sin(t * 1.30));
    vec2 q2 = vec2(0.10 + 0.30 * sin(t * 0.70 + 2.0), -0.20 + 0.12 * cos(t * 1.00 + 0.5));
    vec2 q3 = vec2(-0.35 * asp * 0.5 + 0.20 * cos(t * 0.60 + 4.0), -0.40 + 0.10 * sin(t * 0.90 + 1.0));
    vec2 q4 = vec2(0.55 * asp * 0.5 + 0.18 * sin(t * 0.95 + 3.0), -0.35 + 0.16 * cos(t * 0.75 + 2.0));

    float k = 1.7;
    float w0 = 1.0 / pow(dot(w - q0, w - q0) + 0.02, k);
    float w1 = 1.0 / pow(dot(w - q1, w - q1) + 0.02, k);
    float w2 = 1.0 / pow(dot(w - q2, w - q2) + 0.02, k);
    float w3 = 1.0 / pow(dot(w - q3, w - q3) + 0.02, k);
    float w4 = 1.0 / pow(dot(w - q4, w - q4) + 0.02, k);
    vec3 col = (l0 * w0 + l1 * w1 + l2 * w2 + l3 * w3 + l4 * w4) / (w0 + w1 + w2 + w3 + w4);

    float sheen = noise(w * 2.2 + vec2(t * 0.5, 0.0));
    sheen = smoothstep(0.35, 0.95, sheen);
    col += mix(0.03, 0.06, d) * sheen * (0.4 + 0.6 * intensity);

    float vig = 1.0 - mix(0.10, 0.30, d) * smoothstep(0.4, 1.3, length(p * vec2(0.8, 1.0)));
    col *= vig;

    float grain = hash(gl_FragCoord.xy * 0.5 + floor(time * 8.0)) - 0.5;
    col += grain * mix(0.010, 0.016, d);
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
