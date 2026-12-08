// The reflection of a case (Case3D.qml): the world position, for the fade below the floor.
VARYING vec3 wpos;
VARYING vec2 uv;
void MAIN()
{
    wpos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
    uv = UV0;
    POSITION = MODELVIEWPROJECTION_MATRIX * vec4(VERTEX, 1.0);
}
