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

float hash1(float x)
{
    return fract(sin(x * 127.1) * 43758.5453);
}

float hash(vec2 p)
{
    vec3 q = fract(vec3(p.xyx) * vec3(0.1127, 0.1319, 0.0971));
    q += dot(q, q.yzx + 41.7);
    return fract((q.x + q.y) * q.z);
}

float noise1(float x)
{
    float i = floor(x);
    float f = fract(x);
    float u = f * f * (3.0 - 2.0 * f);
    return mix(hash1(i), hash1(i + 1.0), u);
}

float range(float x, float seed)
{
    float v = 0.0;
    float a = 0.5;
    float f = 1.0;
    for (int i = 0; i < 5; i++) {
        float n = noise1(x * f + seed * 13.0);
        v += a * (1.0 - abs(n * 2.0 - 1.0));
        f *= 2.1;
        a *= 0.48;
    }
    return v;
}

float noise(vec2 p)
{
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.02;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);

    vec2 sun = vec2(0.28 * asp, 0.16) + m * vec2(-0.006, 0.004);
    float sd = length(p - sun);
    vec3 skyL = mix(vec3(0.99, 0.88, 0.78), vec3(0.52, 0.70, 0.92), smoothstep(-0.05, 0.5, p.y));
    skyL += vec3(1.0, 0.85, 0.65) * 0.30 * exp(-sd * 4.0);
    skyL = mix(skyL, vec3(1.0, 0.98, 0.92), smoothstep(0.05, 0.04, sd));
    vec3 skyD = mix(mix(vec3(0.16, 0.13, 0.26), acc * 0.3, 0.25), vec3(0.012, 0.016, 0.04), smoothstep(-0.1, 0.5, p.y));
    skyD += vec3(0.75, 0.80, 1.0) * 0.12 * exp(-sd * 5.0);
    skyD = mix(skyD, vec3(0.90, 0.92, 1.0), smoothstep(0.035, 0.028, sd));
    float st = step(0.996, hash(floor(p * 260.0))) * smoothstep(0.0, 0.4, p.y);
    skyD += st * 0.5;
    vec3 col = mix(skyL, skyD, d);

    vec3 farL = vec3(0.80, 0.80, 0.88);
    vec3 nearL = mix(vec3(0.20, 0.30, 0.42), acc * 0.4, 0.25);
    vec3 farD = vec3(0.13, 0.12, 0.24);
    vec3 nearD = vec3(0.012, 0.014, 0.03);
    vec3 fogL = vec3(1.0, 0.93, 0.88);
    vec3 fogD = mix(vec3(0.20, 0.18, 0.34), acc * 0.35, 0.2);
    float k = 0.35 + 0.9 * intensity;

    for (int n = 0; n < 5; n++) {
        float i = float(n);
        float z = i / 4.0;
        float x = p.x * (0.9 + i * 0.35) + m.x * 0.02 * (i + 1.0) + i * 5.1;
        float h = 0.06 - i * 0.09 + (0.10 + 0.05 * i) * (range(x, i) - 0.45) + m.y * 0.003 * i;
        float cover = smoothstep(0.0012, -0.0012, p.y - h);
        float depth = clamp((h - p.y) * 4.0, 0.0, 1.0);
        vec3 rock = mix(mix(farL, nearL, z), mix(farD, nearD, z), d);
        float rim = exp(-max(h - p.y, 0.0) * 120.0) * (1.0 - z * 0.6);
        rock += rim * mix(vec3(0.10, 0.07, 0.04), vec3(0.05, 0.05, 0.09), d) * k;
        vec3 fogc = mix(fogL, fogD, d);
        rock = mix(rock, fogc, depth * 0.35 * (1.0 - z * 0.5) * k);
        col = mix(col, rock, cover);
        float mist = noise(vec2(p.x * 2.5 + t * (1.0 + i), p.y * 6.0 + i * 3.0));
        float band = exp(-pow((p.y - h + 0.02) * 14.0, 2.0));
        col = mix(col, fogc, band * smoothstep(0.35, 0.85, mist) * 0.45 * k * (1.0 - z * 0.4));
    }

    col *= 1.0 - mix(0.10, 0.28, d) * smoothstep(0.5, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
