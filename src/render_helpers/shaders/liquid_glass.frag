// Independent convex bevel approximation informed by liquid-rust
// (al1h3n, MIT OR Apache-2.0) and https://kube.io/blog/liquid-glass-css-svg/.
uniform vec4 liquid_optics;

vec2 hks_geo_delta_to_uv(vec2 delta) {
    vec2 a = input_to_geo[0].xy * geo_size;
    vec2 b = input_to_geo[1].xy * geo_size;
    float det = a.x * b.y - a.y * b.x;
    if (abs(det) < 0.000001) return vec2(0.0);
    return vec2(b.y * delta.x - b.x * delta.y,
                a.x * delta.y - a.y * delta.x) / det;
}

vec3 hks_optical_field(vec2 p) {
    vec2 h = geo_size * 0.5;
    vec2 rel = p - h;
    vec2 side = mix(vec2(-1.0), vec2(1.0), step(vec2(0.0), rel));
    vec2 edge = h - abs(rel);
    float r = 0.0;
    vec2 center = h;
    if (p.x < corner_radius.x && p.y < corner_radius.x) {
        r=corner_radius.x; center=vec2(r);
    } else if (geo_size.x-p.x < corner_radius.y && p.y < corner_radius.y) {
        r=corner_radius.y; center=vec2(geo_size.x-r,r);
    } else if (geo_size.x-p.x < corner_radius.z && geo_size.y-p.y < corner_radius.z) {
        r=corner_radius.z; center=geo_size-vec2(r);
    } else if (p.x < corner_radius.w && geo_size.y-p.y < corner_radius.w) {
        r=corner_radius.w; center=vec2(r,geo_size.y-r);
    }
    if (r > 0.0) {
        vec2 radial=p-center;
        vec2 v=abs(radial)/r;
        float e = HKS_OPTICAL_CORNER_EXPONENT;
        float l = pow(max(pow(v.x, e) + pow(v.y, e), 0.00000001), 1.0/e);
        vec2 g = pow(v/max(l, 0.0001), vec2(e-1.0));
        float gl = max(length(g), 0.1);
        return vec3(r*(1.0-l)/gl, sign(radial)*g/gl);
    }
    return edge.x < edge.y ? vec3(edge.x, side.x, 0.0) : vec3(edge.y, 0.0, side.y);
}

float hks_bend(float slope, float eta) {
    float theta = atan(slope);
    return tan(theta - asin(clamp(sin(theta)/eta, -1.0, 1.0)));
}

vec4 hks_optical_sample(vec2 uv, vec2 p) {
    vec3 field = hks_optical_field(p);
    float depth = clamp(liquid_optics.y, 1.0, max(1.0, min(geo_size.x,geo_size.y)*0.5));
    float t = clamp(field.x/depth, 0.0, 1.0);
    if (t >= 1.0 || field.x < 0.0) return texture2D(tex, clamp(uv, 0.0, 1.0));
    float q = 1.0-t;
    float slope = q*q*q * pow(max(1.0-q*q*q*q, 0.00001), -0.75);
    vec2 delta = hks_geo_delta_to_uv(-field.yz * liquid_optics.x * depth);
    float disp = liquid_optics.z * 0.25;
    vec4 c = texture2D(tex, clamp(uv + delta*hks_bend(slope,1.50),0.0,1.0));
    if (disp > 0.0) {
        c.r = texture2D(tex, clamp(uv+delta*hks_bend(slope,1.50-disp),0.0,1.0)).r;
        c.b = texture2D(tex, clamp(uv+delta*hks_bend(slope,1.50+disp),0.0,1.0)).b;
    }
    float facing = dot(field.yz, vec2(-0.6,-0.8));
    float rim = exp(-max(field.x,0.0)*max(niri_scale,0.001));
    float glint = liquid_optics.w*rim*(max(facing,0.0)+0.4*max(-facing,0.0));
    c.rgb = mix(c.rgb, vec3(c.a), clamp(glint,0.0,1.0));
    return c;
}

vec4 hks_liquid_sample(vec2 uv, vec2 p) {
    vec3 f = hks_optical_field(p);
    if (f.x >= liquid_optics.y+1.0) return texture2D(tex,uv);
    float d = 0.25/max(niri_scale,0.001);
    vec2 a = vec2(d,d), b = vec2(d,-d);
    return 0.25*(hks_optical_sample(uv+hks_geo_delta_to_uv(a),p+a)
                +hks_optical_sample(uv-hks_geo_delta_to_uv(a),p-a)
                +hks_optical_sample(uv+hks_geo_delta_to_uv(b),p+b)
                +hks_optical_sample(uv-hks_geo_delta_to_uv(b),p-b));
}
