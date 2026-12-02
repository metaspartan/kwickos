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

vec3 hueShift(vec3 c, float a)
{
    vec3 k = vec3(0.57735);
    float ca = cos(a);
    return c * ca + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - ca);
}

vec4 layer(vec2 p, float cells, float depth, float t, vec3 acc, float seed)
{
    vec2 q = p * cells + vec2(seed * 7.3, seed * 3.1);
    q.y += t * (0.18 + depth * 0.25);
    q.x += sin(t * 0.3 + seed) * 0.4;
    vec2 id = floor(q);
    vec2 f = fract(q);
    float h = hash(id + seed);
    if (h < 0.45)
        return vec4(0.0);
    float r = 0.16 + 0.22 * hash(id + seed + 1.7);
    vec2 c = vec2(hash(id + seed + 2.9), hash(id + seed + 4.3)) * (1.0 - 2.0 * (r + 0.07)) + r + 0.07;
    c += 0.06 * vec2(sin(t * 0.9 + h * 30.0), cos(t * 0.7 + h * 20.0));
    float d = length(f - c) / r;
    float blur = 0.08 + depth * 0.5;
    float disk = smoothstep(1.0, 1.0 - blur, d);
    float rim = smoothstep(1.0 - blur * 0.6 - 0.12, 1.0 - blur * 0.3, d) * disk * (1.0 - depth);
    float a = disk * (0.55 + 0.45 * hash(id + seed + 6.1)) * (0.35 + 0.65 * (1.0 - depth));
    float tw = 0.75 + 0.25 * sin(t * 2.0 + h * 40.0);
    vec3 col = hueShift(acc, (hash(id + seed + 8.8) - 0.5) * 1.3);
    col = normalize(col + 0.05) * 1.1;
    col = mix(col, vec3(1.0, 0.80, 0.62), step(0.88, hash(id + seed + 9.9)) * 0.5);
    return vec4(col * (1.0 + rim * 0.6), a * tw);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.08;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);

    float g = smoothstep(-0.6, 0.6, p.y + 0.25 * p.x);
    vec3 bgD = mix(vec3(0.010, 0.012, 0.025), mix(vec3(0.02, 0.03, 0.06), acc * 0.18, 0.5), g);
    bgD += acc * 0.10 * exp(-dot(p - vec2(-0.4, -0.25), p - vec2(-0.4, -0.25)) * 2.5);
    vec3 bgL = mix(vec3(0.97, 0.95, 0.96), mix(vec3(0.86, 0.90, 0.97), mix(vec3(1.0), acc, 0.35), 0.45), g);
    vec3 col = mix(bgL, bgD, d);

    float gain = 0.25 + 0.95 * intensity;
    vec4 a = layer(p + m * 0.012, 2.4, 0.95, t, acc, 1.0);
    vec4 b = layer(p + m * 0.026, 3.6, 0.55, t, acc, 5.0);
    vec4 c = layer(p + m * 0.045, 5.5, 0.15, t, acc, 9.0);

    vec3 addD = (a.rgb * a.a * 0.35 + b.rgb * b.a * 0.45 + c.rgb * c.a * 0.55) * gain;
    vec3 colD = col + addD;
    colD = 1.0 - exp(-colD * 1.4);

    vec3 colL = col;
    colL = mix(colL, mix(colL, a.rgb, 0.5) + 0.12, a.a * 0.30 * gain);
    colL = mix(colL, mix(colL, b.rgb, 0.55) + 0.10, b.a * 0.36 * gain);
    colL = mix(colL, mix(colL, c.rgb, 0.6) + 0.08, c.a * 0.42 * gain);

    col = mix(colL, colD, d);
    col *= 1.0 - mix(0.08, 0.3, d) * smoothstep(0.5, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
