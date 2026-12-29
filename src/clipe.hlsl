// Por cima do videoclipe: escurece, puxa para as cores da capa e fecha as bordas com fumaca. A saida e transparente, ja multiplicada pelo alfa.
cbuffer P : register(b0) {
    float4 T;    // largura, altura, tempo, quanto aparece
    float4 A;    // escurecer, cor, fumaca, graves
    float4 cor[2];
};
float acaso(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float ruido(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(acaso(i), acaso(i + float2(1, 0)), f.x), lerp(acaso(i + float2(0, 1)), acaso(i + 1), f.x), f.y);
}
float nuvem(float2 p) { float s = 0, a = 0.5; [loop] for (int i = 0; i < 4; i++) { s += a * ruido(p); p = mul(float2x2(1.6, 1.2, -1.2, 1.6), p) + 2.7; a *= 0.5; } return s; }
float4 sobre(float3 c, float a, float4 b) { return float4(c * a, a) + b * (1 - a); }
float4 ps(float4 at : SV_Position) : SV_Target {
    float2 uv = at.xy / T.xy, q = uv * 2 - 1;
    float4 o = float4(0, 0, 0, saturate(0.85 * A.x * (0.82 + 0.18 * saturate(dot(q, q)))));
    o = sobre(lerp(cor[0].rgb, cor[1].rgb, uv.y) * 0.75, saturate(A.y * 0.7 * (0.9 + 0.3 * A.w)), o);
    // A fumaca entra pelas bordas e anda devagar.
    float2 p = float2(uv.x * T.x / T.y, uv.y) * 2.6;
    float n = nuvem(p + float2(T.z * 0.05, -T.z * 0.035) + nuvem(p * 0.7 - T.z * 0.04));
    float borda = max(abs(q.x), abs(q.y) * 0.96);
    o = sobre(cor[1].rgb * (0.05 + 0.16 * n * n + 0.05 * A.w), saturate(smoothstep(0.45, 1.12, borda + (n - 0.45) * 0.75) * A.z), o);
    return o * T.w;
}
