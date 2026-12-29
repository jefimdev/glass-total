// A camada de vidro viva: tudo e calculado a partir da distancia ate a borda da janela.
cbuffer P : register(b0) {
    float4 rect;      // x, y, largura, altura da janela dentro da camada
    float4 cor[4];
    float4 A;         // tempo, raio, espessura, opacidade da borda
    float4 B;         // modo, velocidade, repeticoes, aparecimento
    float4 G;         // brilho: tamanho, forca, respiracao, margem
    float4 I;         // brilho interno: tamanho, forca; relevo; prisma
    float4 S;         // reflexo: opacidade, largura, angulo, intervalo
    float4 M;         // mouse: x, y, raio, forca
    float4 N;         // mouse por dentro, granulado, faiscas, forma
    float4 L;         // liquido: amplitude, ondas; tinta: opacidade; escala
    float4 corMouse, corTinta;
};
static const float TAU = 6.2831853;

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 2 ? 3 : -1, i == 1 ? 3 : -1, 0, 1); }

float hash(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }

float caixa(float2 p, float2 h, float r, float n) {
    float2 q = abs(p) - (h - r), m = max(q, 0);
    return pow(pow(m.x, n) + pow(m.y, n) + 1e-6, 1 / n) + min(max(q.x, q.y), 0) - r;
}
// Posicao ao longo do contorno, 0 a 1, no sentido horario.
float contorno(float2 p, float2 h) {
    float2 c = clamp(p, -h, h);
    float4 e = float4(c.y + h.y, h.x - c.x, h.y - c.y, c.x + h.x);
    float w = 2 * h.x, a = 2 * h.y, m = min(min(e.x, e.y), min(e.z, e.w)), s;
    if (m == e.x) s = c.x + h.x;
    else if (m == e.y) s = w + c.y + h.y;
    else if (m == e.z) s = w + a + h.x - c.x;
    else s = 2 * w + a + h.y - c.y;
    return s / (2 * (w + a));
}
float3 paleta(float t) {
    t = frac(t) * 4;
    uint i = (uint)t % 4;
    return lerp(cor[i].rgb, cor[(i + 1) % 4].rgb, smoothstep(0, 1, frac(t)));
}
void sobre(inout float4 o, float3 c, float a) { a = saturate(a); o.rgb = c * a + o.rgb * (1 - a); o.a = a + o.a * (1 - a); }

float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 h = rect.zw * .5, p = pos.xy - rect.xy - h;
    float T = A.x, esc = L.w, r = clamp(A.y, .01, min(h.x, h.y));
    float d = caixa(p, h, r, N.w);
    if (d > G.w) return 0;
    float2 e = float2(1, 0);
    float2 nrm = normalize(float2(caixa(p + e.xy, h, r, N.w) - caixa(p - e.xy, h, r, N.w), caixa(p + e.yx, h, r, N.w) - caixa(p - e.yx, h, r, N.w)) + 1e-5);
    float t = contorno(p, h);
    float ondas = round(L.y);
    d += L.x * (sin((t * ondas + T * .21) * TAU) + .5 * sin((t * (ondas * 2 + 1) - T * .33) * TAU)) / 1.5;

    float vel = B.y, modo = B.x, rep = max(1, round(B.z));
    float3 c = paleta(t * rep + (modo < .5 ? 0 : T * vel * .2));
    float forca = 1;
    if (modo > 1.5 && modo < 2.5) forca = .35 + .65 * (.5 + .5 * sin(T * vel * TAU * .4));       // pulsar
    else if (modo > 2.5 && modo < 3.5) { float f = frac(t * rep - T * vel * .25); forca = .12 + pow(f, 5) * smoothstep(1, .97, f) * 1.4; } // cometa
    else if (modo > 3.5 && modo < 4.5) forca = .2 + .8 * pow(.5 + .5 * sin((t * rep - T * vel * .2) * TAU * 2), 2); // ondas
    else if (modo > 4.5) c = paleta(T * vel * .1);                                               // trocar de cor
    float resp = 1 - G.z * (.5 + .5 * sin(T * 1.6));
    float perto = M.w > 0 ? exp(-pow(length(pos.xy - M.xy) / max(M.z, 1), 2) * 2.5) * M.w : 0;
    float dentro = smoothstep(.75, -.75, d);
    float4 o = 0;

    if (dentro > 0) {
        sobre(o, corTinta.rgb, L.z * dentro);
        if (I.y > 0) sobre(o, c, exp(d / max(I.x, 1) * 3) * I.y * forca * resp * dentro);
        if (I.w > 0) {
            float3 arco = .5 + .5 * cos(TAU * (d / (40 * esc) + t * 2 + T * .04 + float3(0, .33, .67)));
            sobre(o, arco, exp(d / (7 * esc)) * I.w * dentro);
        }
        if (S.x > 0) {
            float2 dir = float2(cos(S.z), sin(S.z));
            float vao = dot(h, abs(dir)), passo = frac(T / max(S.w, .2));
            float x = dot(p, dir) - lerp(-vao - S.y * 2, vao + S.y * 2, passo);
            sobre(o, 1, (exp(-pow(x / S.y, 2) * 4) + .5 * exp(-pow((x + S.y * 1.1) / (S.y * .3), 2) * 4)) * S.x * dentro);
        }
        sobre(o, corMouse.rgb, perto * N.x * dentro);
        if (N.y > 0) sobre(o, hash(floor(pos.xy)) > .5 ? 1 : 0, N.y * hash(floor(pos.xy) + 7) * dentro);
    }
    if (d > 0 && G.y > 0) {
        float g = exp(-d / max(G.x, 1) * 3) * smoothstep(G.w, G.w * .55, d);
        sobre(o, lerp(c, corMouse.rgb, saturate(perto)), g * (G.y * forca * resp + perto * .5) * (1 - dentro));
    }
    float faixa = smoothstep(.75, -.75, abs(d + A.z * .5) - A.z * .5) * step(.01, A.z);
    sobre(o, lerp(c, corMouse.rgb, saturate(perto)), faixa * saturate(A.w * forca + perto));
    if (I.z > 0) {
        float luz = dot(nrm, normalize(float2(-.45, -.9)));
        float fio = smoothstep(1.6 * esc, 0, abs(d + A.z + .8 * esc));
        sobre(o, luz > 0 ? 1 : 0, fio * abs(luz) * I.z * (luz > 0 ? 1 : .45));
    }
    if (N.z > 0) {
        float volta = 2 * (rect.z + rect.w), n = max(8, floor(volta / (26 * esc))), id = floor(t * n);
        float fase = T * (.5 + hash(float2(id, 3)) * .9) + hash(float2(id, 9)) * 7;
        float2 q = float2((frac(t * n) - .5) * volta / n, d + A.z * .5 - (hash(float2(id, floor(fase))) - .3) * 9 * esc);
        float br = pow(saturate(sin(frac(fase) * TAU * .5)), 4) * step(.45, hash(float2(id, floor(fase) + 5)));
        sobre(o, lerp(c, 1, .6), exp(-dot(q, q) / (2.6 * esc * esc)) * br * N.z);
    }
    return o * B.w;
}
