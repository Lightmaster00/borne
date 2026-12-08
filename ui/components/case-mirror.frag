// The reflection of a case (Case3D.qml): its pictures, fading out below the floor.
VARYING vec3 wpos;
VARYING vec2 uv;
void MAIN()
{
    vec4 c = useMap > 0.5 ? texture(map, uv) : vec4(tint.rgb, 1.0);
    // Fades out with the distance below the floor.
    float a = strength * pow(clamp(1.0 - (floorY - wpos.y) / reach, 0.0, 1.0), 2.2);
    FRAGCOLOR = vec4(c.rgb * a, a);
}
