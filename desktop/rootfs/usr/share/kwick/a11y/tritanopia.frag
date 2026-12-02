#version 300 es
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
out vec4 fragColor;

vec3 toLms(vec3 c) {
    return vec3(dot(c, vec3(17.8824, 43.5161, 4.11935)), dot(c, vec3(3.45565, 27.1554, 3.86714)), dot(c, vec3(0.0299566, 0.184309, 1.46709)));
}

vec3 toRgb(vec3 l) {
    return vec3(dot(l, vec3(0.0809444479, -0.130504409, 0.116721066)), dot(l, vec3(-0.0102485335, 0.0540193266, -0.113614708)), dot(l, vec3(-0.000365296938, -0.00412161469, 0.693511405)));
}

void main() {
    vec4 c = texture(tex, v_texcoord);
    vec3 lms = toLms(c.rgb);
    vec3 sim = toRgb(vec3(lms.r, lms.g, -0.395913 * lms.r + 0.801109 * lms.g));
    vec3 e = c.rgb - sim;
    vec3 fix = vec3(0.0, 0.7 * e.r + e.g, 0.7 * e.r + e.b);
    fragColor = vec4(clamp(c.rgb + fix, 0.0, 1.0), c.a);
}
