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

float dune(float x, float i, float t)
{
    float f = 0.6 + i * 0.05;
    float s = fract(x * f + i * 0.37 + t * (0.004 + i * 0.002));
    float rise = smoothstep(0.0, 0.78, s);
    float fall = smoothstep(1.0, 0.78, s);
    float shape = rise * rise * (3.0 - 2.0 * rise) * fall;
    float swell = 0.5 + 0.5 * sin(x * (0.35 + i * 0.07) + i * 2.1);
    return shape * (0.55 + 0.45 * swell);
}

float slope(float x, float i, float t)
{
    float e = 0.003;
    return (dune(x + e, i, t) - dune(x - e, i, t)) / (2.0 * e);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.5;
    float d = clamp(dark, 0.0, 1.0);
    vec3 acc = clamp(accent.rgb, 0.0, 1.0);

    vec2 sun = vec2(-0.30 * asp, 0.16) + m * vec2(-0.008, 0.005);
    float sd = length(p - sun);
    vec3 skyL = mix(vec3(1.0, 0.82, 0.66), vec3(0.56, 0.70, 0.90), smoothstep(-0.08, 0.5, p.y));
    skyL += vec3(1.0, 0.70, 0.42) * 0.32 * exp(-sd * 4.5);
    skyL = mix(skyL, vec3(1.0, 0.97, 0.90), smoothstep(0.048, 0.04, sd));
    vec3 skyD = mix(mix(vec3(0.13, 0.11, 0.24), acc * 0.3, 0.2), vec3(0.012, 0.016, 0.045), smoothstep(-0.1, 0.5, p.y));
    skyD += mix(vec3(0.7, 0.75, 0.95), acc, 0.3) * 0.12 * exp(-sd * 6.0);
    skyD = mix(skyD, vec3(0.90, 0.91, 0.98), smoothstep(0.03, 0.024, sd));
    vec3 col = mix(skyL, skyD, d);

    vec3 litL = vec3(1.0, 0.78, 0.58);
    vec3 shdL = vec3(0.78, 0.50, 0.46);
    vec3 litD = mix(vec3(0.30, 0.28, 0.44), acc * 0.45, 0.12);
    vec3 shdD = vec3(0.06, 0.06, 0.14);
    vec3 hazeL = vec3(1.0, 0.86, 0.76);
    vec3 hazeD = vec3(0.14, 0.12, 0.25);
    float k = 0.35 + 0.9 * intensity;

    for (int n = 0; n < 5; n++) {
        float i = float(n);
        float zoom = 1.0 + i * 0.18;
        float x = p.x * zoom + m.x * 0.016 * (i + 1.0) + i * 3.7;
        float base = 0.0 - i * 0.1 + m.y * 0.004 * i;
        float amp = 0.07 + i * 0.022;
        float h = base + amp * dune(x, i, t);
        float below = max(h - p.y, 0.0);
        float cover = smoothstep(0.0015, -0.0015, p.y - h);
        float s = slope(x - below * zoom * 2.2, i, t);
        float light = smoothstep(-0.25, 0.35, s * k + 0.05);
        vec3 sand = mix(mix(shdL, litL, light), mix(shdD, litD, light), d);
        sand *= 1.0 - 0.22 * clamp(below * (4.0 + i), 0.0, 1.0);
        float rip = sin((p.y - h * 0.8) * (110.0 + i * 50.0) + x * 5.0 + sin(x * 2.3) * 2.5);
        sand *= 1.0 + 0.014 * rip * smoothstep(2.5, 4.0, i) * k * light;
        float crest = exp(-below * 300.0) * light;
        sand += crest * mix(vec3(0.18, 0.11, 0.06), vec3(0.08, 0.08, 0.14), d) * k;
        float fog = (1.0 - i / 4.0) * 0.55;
        sand = mix(sand, mix(hazeL, hazeD, d), fog);
        col = mix(col, sand, cover);
    }

    col *= 1.0 - mix(0.10, 0.28, d) * smoothstep(0.5, 1.3, length(p * vec2(0.8, 1.0)));
    col += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 255.0;
    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * qt_Opacity;
}
