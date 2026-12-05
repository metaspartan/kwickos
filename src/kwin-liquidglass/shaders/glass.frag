#version 140

uniform sampler2D uSharp;
uniform sampler2D uBlur;
uniform sampler2D uMean;
uniform vec2 uSize;
uniform vec4 uRect;
uniform vec4 uShape;
uniform float uRadius;
uniform float uBevel;
uniform float uRefract;
uniform float uFrost;
uniform float uDisperse;
uniform float uSpec;
uniform float uTint;
uniform float uStyle;
uniform float uOpacity;
uniform float uScale;
uniform vec2 uLight;
uniform vec3 uPointer;
uniform float uShadow;
uniform float uSat;
uniform vec2 uDark;
uniform float uMul;
uniform float uVeil;
uniform float uAdapt;
uniform vec2 uMilk;

in vec2 vUv;

out vec4 fragColor;

float sdRound(vec2 p, vec2 b, float r)
{
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - r;
}

vec2 edgeNormal(vec2 p, vec2 b, float r)
{
    vec2 s = vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    vec2 q = abs(p) - b + vec2(r);
    if (q.x > 0.0 && q.y > 0.0) {
        return normalize(q) * s;
    }
    return q.x > q.y ? vec2(s.x, 0.0) : vec2(0.0, s.y);
}

vec2 uvAt(vec2 px)
{
    px = clamp(px, vec2(0.5), uSize - vec2(0.5));
    return vec2(px.x / uSize.x, 1.0 - px.y / uSize.y);
}

float luma(vec3 c)
{
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

float hash(vec2 p)
{
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

void main()
{
    vec2 px = vUv;
    vec2 p = px - uRect.xy;
    vec2 b = uRect.zw;
    float r = min(uRadius, min(b.x, b.y));
    float d = sdRound(p, b, r);
    float cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        if (uShadow <= 0.001) {
            discard;
        }
        float ds = max(sdRound(p - vec2(0.0, 2.0 * uScale), b, r), 0.0) / uScale;
        float sh = uShadow * (0.75 * exp(-ds * ds / 50.0) + 0.25 * exp(-ds / 1.5));
        float bright = smoothstep(0.45, 0.85, luma(texture(uMean, uvAt(uShape.xy)).rgb));
        sh += uShadow * 0.35 * bright * exp(-max(d - 0.5, 0.0) / (0.8 * uScale));
        sh *= uOpacity * clamp(d, 0.0, 1.0);
        if (sh < 0.004) {
            discard;
        }
        fragColor = vec4(0.0, 0.0, 0.0, sh);
        return;
    }

    float bevel = max(uBevel, 1.0);
    float rn = min(max(r, bevel * 1.05), min(b.x, b.y));
    float dn = sdRound(p, b, rn);
    float t = max(-dn, 0.0);
    float x = clamp(t / bevel, 0.0, 1.0);
    float u = 1.0 - x;

    vec2 n2 = vec2(0.0);
    vec3 N = vec3(0.0, 0.0, 1.0);
    vec2 off = vec2(0.0);
    if (u > 0.0) {
        n2 = edgeNormal(p, b, rn);
        if (uRefract > 0.001 || uSpec > 0.001) {
            float slope = min(u * u / sqrt(max(1.0 - u * u, 0.01)), 3.0);
            N = normalize(vec3(n2 * slope, 1.0));
            if (uRefract > 0.001) {
                vec3 T = refract(vec3(0.0, 0.0, -1.0), N, 1.0 / 1.5);
                float thick = bevel * 0.8 * uRefract;
                off = T.xy / max(-T.z, 0.3) * thick;
            }
        }
    }

    float frost = uFrost * mix(0.55, 1.0, smoothstep(0.0, 0.5, x));
    vec2 base = px + off;
    vec3 soft;
    vec3 col;
    if (uDisperse > 0.001 && dot(off, off) > 1e-4) {
        float spread = 0.2 * uDisperse;
        vec2 uvLo = uvAt(px + off * (1.0 - spread));
        vec2 uvMid = uvAt(base);
        vec2 uvHi = uvAt(px + off * (1.0 + spread));
        soft = vec3(texture(uBlur, uvLo).r, texture(uBlur, uvMid).g, texture(uBlur, uvHi).b);
        if (frost < 0.999) {
            vec3 sharp = vec3(texture(uSharp, uvLo).r, texture(uSharp, uvMid).g, texture(uSharp, uvHi).b);
            col = mix(sharp, soft, frost);
        } else {
            col = soft;
        }
    } else {
        vec2 uvMid = uvAt(base);
        soft = texture(uBlur, uvMid).rgb;
        col = frost < 0.999 ? mix(texture(uSharp, uvMid).rgb, soft, frost) : soft;
    }
    col = max(mix(vec3(luma(col)), col, uSat), vec3(0.0));

    float light = 0.0;
    float m = 0.0;
    if (uTint > 0.001 || uAdapt > 0.001) {
        vec2 sc = uShape.xy;
        vec2 sh = uShape.zw;
        vec3 m3 = texture(uMean, uvAt(sc)).rgb * 0.4;
        m3 += texture(uMean, uvAt(sc + vec2(sh.x * 0.6, 0.0))).rgb * 0.3;
        m3 += texture(uMean, uvAt(sc - vec2(sh.x * 0.6, 0.0))).rgb * 0.3;
        float m3Luma = luma(m3);
        m = mix(m3Luma, luma(soft), 0.35);
        light = uAdapt * smoothstep(0.48, 0.62, m3Luma);
    }
    col = mix(col, vec3(1.0), mix(uVeil, 0.4, light));

    if (uTint > 0.001) {
        if (uStyle < 0.5) {
            float darken = uTint * mix(uDark.x, uDark.y, smoothstep(0.3, 0.92, m)) * (1.0 - light);
            float lift = uTint * (1.0 - smoothstep(0.03, 0.25, m)) * 0.08 * (1.0 - light);
            float k = clamp(darken, 0.0, 0.9);
            col = mix(mix(col, vec3(0.05, 0.055, 0.07), k), col * (1.0 - k), uMul) + vec3(lift);
        } else if (uStyle < 1.5) {
            float milk = uTint * mix(uMilk.x, uMilk.y, smoothstep(0.3, 0.9, m));
            col = mix(col, vec3(0.97, 0.975, 0.99), clamp(milk, 0.0, 0.9));
        }
    }

    if (uSpec > 0.001 || uPointer.z > 0.001) {
        float thin = exp(-t / (0.75 * uScale));
        float spec = 0.0;
        if (uSpec > 0.001) {
            if (u <= 0.0) {
                n2 = edgeNormal(p, b, rn);
            }
            vec2 L = normalize(uLight);
            float facing = dot(n2, L);
            float lit = max(facing, 0.0);
            float back = max(-facing, 0.0);
            float env = mix(0.8, 1.25, smoothstep(0.1, 0.85, luma(soft)));
            float band = exp(-t / (bevel * 0.25));
            spec = thin * (0.22 + 1.1 * pow(lit, 1.5) + 0.4 * pow(back, 2.0));
            spec += band * (0.08 * pow(lit, 3.0) + 0.03 * pow(back, 3.0));
            spec *= env;
        }
        float near = 0.0;
        if (uPointer.z > 0.001) {
            vec2 dp = px - uPointer.xy;
            float reach = 80.0 * uScale;
            near = uPointer.z * exp(-dot(dp, dp) / (2.0 * reach * reach));
        }
        col += vec3(spec * uSpec + near * 0.04 + near * thin * 0.35 * uSpec);
        if (uSpec > 0.001 && u > 0.0) {
            float fres = pow(1.0 - N.z, 2.0);
            float glow = u * u * u * 0.02;
            col = mix(col, vec3(1.0), clamp((fres * 0.05 + glow) * uSpec, 0.0, 1.0));
        }
    }
    col += vec3((hash(px) - 0.5) / 255.0);
    col = clamp(col, 0.0, 1.0);

    float a = cover * uOpacity;
    fragColor = vec4(col * a, a);
}
