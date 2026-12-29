// O fundo vivo: seis desenhos, sempre nas cores do tema (ou da capa da musica).
cbuffer P : register(b0) {
    float4 cor[4];
    float4 fundo;     // cor de fundo; w: qual desenho
    float4 T;         // tempo, largura, altura, forca
    float4 S;         // graves, medios, agudos, quanto da capa aparece
};
Texture2D capa : register(t0);
SamplerState liso : register(s0);
static const float TAU = 6.2831853;

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 2 ? 3 : -1, i == 1 ? 3 : -1, 0, 1); }
float hash(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float2 hash2(float2 p) { return float2(hash(p), hash(p + 17.7)); }
float ruido(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
}
float fbm(float2 p) { float s = 0, a = 0.5; [loop] for (int i = 0; i < 4; i++) { s += a * ruido(p); p = mul(float2x2(1.6, 1.2, -1.2, 1.6), p) + 3.1; a *= 0.5; } return s; }
float3 paleta(float t) { t = frac(t) * 4; uint i = (uint)t % 4; return lerp(cor[i].rgb, cor[(i + 1) % 4].rgb, smoothstep(0, 1, frac(t))); }

float3 aurora(float2 uv, float a, float t) {
    float3 c = fundo.rgb * (1.25 - 0.6 * uv.y);
    float2 q = float2(uv.x * a, uv.y);
    [loop] for (int i = 0; i < 4; i++) {
        float f = i;
        float x = q.x * (0.9 + f * 0.35) + t * (0.05 + 0.02 * f) + f * 7.3;
        float base = 0.42 + 0.1 * f + 0.17 * (fbm(float2(x, t * 0.06 + f)) - 0.5) + 0.05 * sin(x * 2.1 + t * 0.21);
        float d = base - uv.y;
        // Cai de uma vez embaixo e se desfaz para cima, em cortinas.
        float veu = smoothstep(-0.035, 0.02, d) * exp(-max(d, 0) * (5.4 - 1.8 * S.x));
        float fios = 0.55 + 0.45 * ruido(float2(x * 11, t * 0.35 + f * 3)) * (1 + S.z);
        c += paleta(f * 0.25 + x * 0.05 + d * 0.5) * veu * fios * (0.42 + 0.4 * S.x) * T.w;
    }
    float2 g = floor(q * 190);
    float e = hash(g);
    c += step(0.9972, e) * (0.6 + 0.4 * sin(t * (1 + e * 3) + e * 90)) * (1 - uv.y) * 0.7;
    return c;
}
float3 ondas(float2 uv, float a, float t) {
    float3 c = fundo.rgb * (0.8 + 0.5 * uv.y);
    [loop] for (int i = 0; i < 9; i++) {
        float f = i / 8.0;
        float x = uv.x * a;
        float y = 0.55 + (f - 0.5) * 0.42 + sin(x * (1.3 + f) + t * (0.32 + 0.2 * f) + f * 5) * (0.075 + 0.06 * S.x) + sin(x * 3.1 - t * 0.24 + f * 11) * (0.025 + 0.05 * S.y);
        float d = abs(uv.y - y);
        float3 k = paleta(f * 0.8 + t * 0.015 + uv.x * 0.15);
        c += k * (0.0021 / (d + 0.0022) * 0.34 + exp(-d * 26) * 0.1) * (0.8 + S.x * 0.9) * T.w;
    }
    return c;
}
float3 bolhas(float2 uv, float a, float t) {
    float3 c = lerp(fundo.rgb * 1.35, fundo.rgb * 0.7, uv.y);
    float2 q = float2(uv.x * a, uv.y);
    c += paleta(0.1) * exp(-length(q - float2(a * 0.2, 0.1)) * 2.4) * 0.35 * T.w + paleta(0.6) * exp(-length(q - float2(a * 0.85, 0.95)) * 2.2) * 0.4 * T.w;
    [loop] for (int i = 0; i < 16; i++) {
        float2 h = hash2(float2(i, i * 3.7 + 1));
        float r = (0.045 + 0.13 * h.y * h.y) * (1 + 0.18 * S.x);
        float v = 0.012 + 0.022 * h.x;
        float y = 1.25 - frac(h.y * 5.3 + t * v) * 1.5;
        float2 o = float2(h.x * a + 0.05 * sin(t * 0.25 + i * 2.4), y);
        float d = length(q - o);
        float3 k = paleta(i * 0.13 + 0.02 * t);
        float dentro = smoothstep(r, r - 0.004, d);
        float beira = smoothstep(r * 0.62, r, d) * dentro;
        float2 l = (q - o) / r;
        c += k * (dentro * 0.07 + beira * 0.42 + exp(-max(d - r, 0) * 34) * 0.09) * T.w;
        c += exp(-dot(l - float2(-0.38, -0.45), l - float2(-0.38, -0.45)) * 26) * dentro * 0.55 * T.w;
    }
    return c;
}
float3 particulas(float2 uv, float a, float t) {
    float2 q = float2(uv.x * a, uv.y);
    float3 c = fundo.rgb * (1.15 - 0.4 * length(uv - 0.5));
    c += paleta(fbm(q * 1.3 + t * 0.03)) * fbm(q * 2 - t * 0.04) * 0.2 * T.w;
    [loop] for (int k = 0; k < 3; k++) {
        float z = 5 + k * 5;
        float2 p = q * z + float2(t * (0.09 + 0.05 * k), t * 0.045 * (k + 1));
        float2 g = floor(p);
        [loop] for (int y = -1; y <= 1; y++) [loop] for (int x = -1; x <= 1; x++) {
            float2 n = g + float2(x, y), h = hash2(n + k * 31);
            float2 o = n + 0.5 + 0.38 * float2(sin(t * (0.3 + h.x) + h.y * TAU), cos(t * (0.25 + h.y) + h.x * TAU));
            float d = length(p - o), r = 0.03 + 0.06 * h.x;
            float pisca = 0.5 + 0.5 * sin(t * (0.6 + h.y * 1.6) + h.x * 30);
            c += paleta(h.x + k * 0.2) * (smoothstep(r, r * 0.3, d) * 0.7 + 0.012 / (d * d + 0.03)) * pisca * (0.4 + 0.9 * (h.y < 0.5 ? S.x : S.z)) * T.w * step(0.28, h.y);
        }
    }
    return c;
}
float3 tinta(float2 uv, float a, float t) {
    float2 q = float2(uv.x * a, uv.y) * 1.35;
    float2 w = float2(fbm(q + t * 0.05), fbm(q + float2(5.2, 1.3) - t * 0.04));
    float2 r = float2(fbm(q + 2.6 * w + float2(1.7, 9.2) + t * 0.035), fbm(q + 2.6 * w + float2(8.3, 2.8) - t * 0.03));
    float f = fbm(q + (2.4 + 0.9 * S.x) * r);
    float3 c = lerp(fundo.rgb, paleta(f * 1.1 + w.x * 0.5 + t * 0.01), smoothstep(0.22, 0.78, f) * 0.92);
    c = lerp(c, paleta(r.y + 0.35), saturate(length(w) - 0.45) * 0.75);
    // Um brilho nas dobras, como tinta molhada.
    float e = fbm(q + (2.4 + 0.9 * S.x) * r + 0.02) - f;
    return lerp(fundo.rgb, c * (0.62 + 0.5 * f) + saturate(e * 9) * 0.3, saturate(0.35 + 0.6 * T.w));
}
float3 disco(float2 uv, float a, float t) {
    float2 q = uv + 0.045 * float2(sin(uv.y * 5 + t * 0.23), cos(uv.x * 6 - t * 0.19)) * (1 + S.x);
    float3 c = 0;
    // A capa bem desfocada, que respira.
    [loop] for (int i = 0; i < 12; i++) { float g = i * 2.39996, r = 0.05 * sqrt(i + 0.5); c += capa.SampleLevel(liso, saturate((q - 0.5) * (0.86 - 0.05 * S.x) + 0.5 + r * float2(cos(g), sin(g))), 0).rgb; }
    c = c / 12;
    float l = dot(c, float3(0.3, 0.59, 0.11));
    c = lerp(l.xxx, c, 1.25) * (0.5 + 0.14 * S.x) * saturate(0.4 + 0.6 * T.w);
    return c * (1.12 - 0.75 * dot(uv - 0.5, uv - 0.5) * 2);
}
// Nuvens de poeira em duas cores, com vazios escuros, e estrelas em duas distancias.
float3 nebulosa(float2 uv, float a, float t) {
    float2 q = float2(uv.x * a, uv.y);
    float2 w = float2(fbm(q * 1.4 + t * 0.012), fbm(q * 1.4 + 7.7 - t * 0.010));
    float n = fbm(q * 1.7 + w * 1.6 + float2(t * 0.008, 0));
    float poeira = pow(smoothstep(0.26, 0.80, n), 1.25);
    float lado = smoothstep(0.34, 0.66, fbm(q * 0.9 + 3.3 + t * 0.006) + (uv.y - uv.x) * 0.12);
    float3 c = fundo.rgb * 0.45 * (1 - 0.5 * uv.y);
    c += lerp(paleta(0.02), paleta(0.5), lado) * poeira * (0.72 + 0.35 * S.x) * T.w;
    c *= 0.65 + 0.7 * fbm(q * 5 + w * 3);
    [loop] for (int k = 0; k < 2; k++) {
        float z = 13 + k * 15;
        float2 p = q * z + float2(t * (0.03 + 0.03 * k), t * 0.012), g = floor(p);
        float2 h = hash2(g + k * 57), o = g + 0.2 + 0.6 * h;
        float d = length(p - o), r = 0.02 + 0.055 * h.y * h.y;
        float pisca = 0.55 + 0.45 * sin(t * (0.5 + h.x * 1.8) + h.y * 40);
        float3 cor2 = lerp(paleta(h.x), 1, 0.45);
        c += cor2 * (smoothstep(r, r * 0.25, d) + exp(-d * d * 90) * 0.28) * pisca * step(0.42, h.x) * (0.75 + 0.5 * S.z);
    }
    return c;
}
float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy / T.yz;
    float a = T.y / T.z, t = T.x;
    int n = (int)(fundo.w + 0.5);
    float3 c;
    if (n == 1) c = ondas(uv, a, t); else if (n == 2) c = bolhas(uv, a, t); else if (n == 3) c = particulas(uv, a, t); else if (n == 4) c = tinta(uv, a, t); else if (n == 6) c = nebulosa(uv, a, t); else c = aurora(uv, a, t);
    if (n == 5 && S.w > 0) c = lerp(c, disco(uv, a, t), S.w);
    // Um grao minimo: sem ele, os degrades mostram degraus.
    c += (hash(pos.xy + frac(t) * 61) - 0.5) / 160;
    return float4(saturate(c), 1);
}
