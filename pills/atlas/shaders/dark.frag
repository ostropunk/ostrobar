#version 440
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf { mat4 qt_Matrix; float qt_Opacity; float dim; };
layout(binding = 1) uniform sampler2D source;
void main() {
    vec4 c = texture(source, qt_TexCoord0);
    vec3 v = vec3(1.0) - c.rgb;                                   // light ↔ dark
    vec3 h = vec3(dot(vec3(-0.574, 1.430, 0.144), v),             // and each colour back to its own hue
                  dot(vec3( 0.426, 0.430, 0.144), v),             // (a hue turn of 180°)
                  dot(vec3( 0.426, 1.430, -0.856), v));
    fragColor = vec4(clamp(h, 0.0, 1.0) * dim, c.a) * qt_Opacity;
}
