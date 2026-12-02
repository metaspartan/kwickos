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

vec2 hash2(vec2 p)
{
    p = vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)));
    return fract(sin(p) * 43758.5453);
}

float hash(vec2 p)
{
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

float web(vec2 p, float t)
{
    vec2 i = floor(p);
    vec2 f = fract(p);
    float f1 = 8.0;
    float f2 = 8.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 g = vec2(float(x), float(y));
            vec2 o = hash2(i + g);
            o = 0.5 + 0.42 * sin(t + 6.2831 * o);
            float dd = dot(g + o - f, g + o - f);
            if (dd < f1) {
                f2 = f1;
                f1 = dd;
            } else if (dd < f2) {
                f2 = dd;
            }
        }
    }
    return sqrt(f2) - sqrt(f1);
}

vec2 warp(vec2 p, float t)
{
    vec2 q = p;
    q += 0.22 * vec2(sin(q.y * 1.7 + t * 0.9), cos(q.x * 1.5 - t * 0.8));
    q += 0.10 * vec2(sin(q.y * 3.3 - t * 1.1 + 1.7), cos(q.x * 2.9 + t * 0.7 + 0.4));
    return q;
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.25;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);

    vec2 q = warp(p * 2.6 + m * 0.05, t);
    float sharp = mix(26.0, 24.0, d);
    vec2 disp = vec2(0.012, -0.008) * (0.6 + intensity);
    float cr = exp(-web(q * 1.6 + disp, t) * sharp);
    float cg = exp(-web(q * 1.6, t) * sharp);
    float cb = exp(-web(q * 1.6 - disp, t) * sharp);
    vec3 c = vec3(cr, cg, cb);
    float c2 = exp(-web(warp(p * 4.3 - m * 0.03, t * 1.3) * 1.3 + 4.0, t * 1.2) * 22.0);
    c = c * 0.8 + c2 * 0.35;
    float big = 0.5 + 0.5 * sin(p.x * 1.2 + q.y * 0.6 + t * 0.3) * sin(p.y * 1.5 - q.x * 0.4 - t * 0.2 + 1.0);
    c *= 0.35 + 0.9 * big;

    float shade = 0.5 + 0.5 * sin(q.x * 1.3 + q.y * 0.9 + t * 0.6);
    float g = smoothstep(-0.7, 0.7, p.y - 0.3 * p.x);

    vec3 floorL = mix(vec3(0.70, 0.86, 0.90), vec3(0.88, 0.95, 0.97), g);
    floorL = mix(floorL, mix(floorL, acc, 0.35), 0.4 * (1.0 - g));
    vec3 floorD = mix(vec3(0.004, 0.025, 0.045), mix(vec3(0.01, 0.07, 0.11), acc * 0.25, 0.35), g);

    float k = 0.3 + 0.9 * intensity;
    vec3 lightL = mix(vec3(1.0), vec3(0.9, 1.0, 1.0), 0.5);
    vec3 lightD = mix(vec3(0.55, 0.95, 1.0), acc + 0.25, 0.35);

    vec3 colL = floorL * (0.92 + 0.08 * shade) + lightL * c * 0.42 * k;
    vec3 colD = floorD * (0.8 + 0.4 * shade) + lightD * c * (0.32 + 0.3 * g) * k;
    colD += lightD * 0.05 * shade * g;

    vec3 col = mix(colL, colD, d);
    col *= 1.0 - mix(0.12, 0.35, d) * smoothstep(0.4, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
