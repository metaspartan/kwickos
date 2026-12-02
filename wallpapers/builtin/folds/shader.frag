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

vec4 sheet(vec2 p, float i, float t, vec3 tint, float dk)
{
    float x = p.x;
    float ph = i * 1.9;
    float yc = 0.30 - i * 0.17 + 0.16 * sin(x * 1.1 + ph + t) + 0.06 * sin(x * 2.3 - ph * 1.3 + t * 0.7) + 0.12 * x * (0.5 - mod(i, 2.0));
    float w = 0.10 + 0.05 * sin(x * 1.7 + ph * 2.0 - t * 0.8) + 0.03 * i;
    float s = (p.y - yc) / w;
    float inside = smoothstep(1.0, 0.97, abs(s));
    float twist = sin(x * 0.9 + ph * 1.4 + t * 0.6);
    float facing = s * twist;
    float shade = smoothstep(-1.2, 1.2, facing);
    float spec = pow(max(0.0, 1.0 - abs(facing - 0.55) * 2.2), 6.0);
    float edge = smoothstep(0.86, 0.99, abs(s)) * inside;
    vec3 lo = tint * mix(0.55, 0.25, dk);
    vec3 hi = mix(tint, vec3(1.0), mix(0.45, 0.25, dk));
    vec3 c = mix(lo, hi, shade) + spec * mix(0.35, 0.5, dk) + edge * mix(0.25, 0.35, dk);
    return vec4(c, inside * mix(0.62, 0.72, dk));
}

float shadow(vec2 p, float i, float t)
{
    float x = p.x;
    float ph = i * 1.9;
    float yc = 0.30 - i * 0.17 + 0.16 * sin(x * 1.1 + ph + t) + 0.06 * sin(x * 2.3 - ph * 1.3 + t * 0.7) + 0.12 * x * (0.5 - mod(i, 2.0));
    float w = 0.10 + 0.05 * sin(x * 1.7 + ph * 2.0 - t * 0.8) + 0.03 * i;
    return smoothstep(w + 0.05, w - 0.02, abs(p.y + 0.03 - yc));
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.06;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);

    vec3 bgL = mix(vec3(0.95, 0.95, 0.97), mix(vec3(0.98), acc, 0.12), smoothstep(-0.6, 0.6, p.y));
    vec3 bgD = mix(vec3(0.012, 0.012, 0.02), acc * 0.08, smoothstep(-0.8, 0.6, p.y + p.x * 0.2));
    vec3 col = mix(bgL, bgD, d);
    float k = 0.4 + 0.75 * intensity;

    for (int n = 0; n < 4; n++) {
        float i = float(n);
        vec2 q = p + m * vec2(0.012, 0.008) * (i + 1.0);
        q = vec2(q.x * cos(0.32) - q.y * sin(0.32), q.x * sin(0.32) + q.y * cos(0.32));
        vec3 tint = hueShift(acc, (i - 1.5) * 0.38);
        float l = dot(tint, vec3(0.299, 0.587, 0.114));
        tint = mix(vec3(l), tint, 0.6 + 0.4 * k);
        col *= 1.0 - shadow(q, i, t) * mix(0.10, 0.45, d);
        vec4 s = sheet(q, i, t, tint, d);
        col = mix(col, s.rgb, s.a);
    }

    col *= 1.0 - mix(0.08, 0.3, d) * smoothstep(0.5, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
