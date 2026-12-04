#version 140

uniform sampler2D uTex;
uniform int uMode;
uniform vec4 uRect;
uniform float uRadius;
uniform vec4 uColor;
uniform vec4 uEdge;
uniform float uScale;

in vec2 vUv;
in vec2 vPx;

out vec4 fragColor;

float sdRound(vec2 p, vec2 b, float r)
{
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - r;
}

void main()
{
    float r = min(uRadius, min(uRect.z, uRect.w));
    float d = sdRound(vPx - uRect.xy, uRect.zw, r);
    if (uMode == 0) {
        float outside = clamp(d + 0.5, 0.0, 1.0);
        if (outside <= 0.0) {
            discard;
        }
        vec4 c = texture(uTex, vUv);
        fragColor = vec4(c.rgb, 1.0) * outside;
        return;
    }
    float fill = clamp(0.5 - d, 0.0, 1.0);
    float halo = (1.0 - smoothstep(0.0, 1.6 * uScale, d)) * (1.0 - fill);
    vec4 body = vec4(uColor.rgb * uColor.a, uColor.a) * fill;
    vec4 ring = vec4(uEdge.rgb * uEdge.a, uEdge.a) * halo;
    fragColor = body + ring * (1.0 - body.a);
}
