// Experimental fixed-extent superellipse, preserving upstream corner bounds.
const float hks_corner_exponent = 3.0;

float hks_corner_distance(vec2 q, float radius) {
    vec2 v = max(q, vec2(0.0)) / max(radius, 0.0001);
    float l = pow(max(pow(v.x, hks_corner_exponent) + pow(v.y, hks_corner_exponent), 0.00000001), 1.0 / hks_corner_exponent);
    vec2 g = pow(v / max(l, 0.0001), vec2(hks_corner_exponent - 1.0));
    return radius * (l - 1.0) / max(length(g), 0.1);
}

float hks_corner_coverage(vec2 coords, vec2 size, vec4 corner_radius) {
    vec2 center;
    float r;
    if (coords.x < corner_radius.x && coords.y < corner_radius.x) {
        r = corner_radius.x; center = vec2(r);
    } else if (size.x - corner_radius.y < coords.x && coords.y < corner_radius.y) {
        r = corner_radius.y; center = vec2(size.x-r,r);
    } else if (size.x - corner_radius.z < coords.x && size.y - corner_radius.z < coords.y) {
        r = corner_radius.z; center = size-vec2(r);
    } else if (coords.x < corner_radius.w && size.y - corner_radius.w < coords.y) {
        r = corner_radius.w; center = vec2(r,size.y-r);
    } else { return 1.0; }
    float dist = hks_corner_distance(abs(coords-center),r);
    return clamp(0.5-dist*niri_scale*2.0,0.0,1.0);
}

float niri_rounding_alpha(vec2 coords, vec2 size, vec4 corner_radius) {
    float d = 0.25/max(niri_scale,0.001);
    vec2 p = min(coords,size-coords);
    float max_r = max(max(corner_radius.x,corner_radius.y),max(corner_radius.z,corner_radius.w));
    if (max_r <= 0.0 || p.x >= max_r+d || p.y >= max_r+d) return 1.0;
    vec2 a = vec2(d,d), b = vec2(d,-d);
    return 0.25*(hks_corner_coverage(coords+a,size,corner_radius)
                +hks_corner_coverage(coords-a,size,corner_radius)
                +hks_corner_coverage(coords+b,size,corner_radius)
                +hks_corner_coverage(coords-b,size,corner_radius));
}
