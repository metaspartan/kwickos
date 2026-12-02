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

void main()
{
    vec2 uv = qt_TexCoord0;
    float asp = resolution.x / max(resolution.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * asp, 0.5 - uv.y);
    vec2 m = (mouse - 0.5) * 2.0;
    float t = time * 0.1;

    float wave = sin(p.x * 2.0 + t + m.x * 0.2) * 0.12 + sin(p.x * 3.7 - t * 0.8) * 0.05;
    float band = smoothstep(0.25, 0.0, abs(p.y - wave)) * intensity;

    vec3 light = mix(vec3(0.96, 0.96, 0.98), accent.rgb, band * 0.6);
    vec3 night = mix(vec3(0.02, 0.02, 0.04), accent.rgb * 0.8, band);
    vec3 col = mix(light, night, dark);

    fragColor = vec4(col, 1.0) * qt_Opacity;
}
