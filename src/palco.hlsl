// O palco da musica: o nome em relevo, a faixa que gira em volta dele, as esferas e a capa em 3D. Alfa pre-multiplicado.
cbuffer P : register(b0) {
    float4 A;     // centro x e y (pixels), pixels por unidade, tempo
    float4 B;     // meia largura e meia altura da textura (unidades), alcance do campo, estilo das letras
    float4 C;     // raio da faixa, meia altura dela, repeticoes, a faixa aparece
    float4 D;     // giro, inclinacao, batida, alfa
    float4 E;     // o centro da faixa abaixo do nome, esferas, a tela em pixels
    float4 frente, lado, faixa;
};
Texture2D campo : register(t0);  // r: distancia da beirada; g e b: a inclinacao da superficie
Texture2D letras : register(t1); // a faixa, ou a capa
Texture2D mesa : register(t2);   // o fundo ja desenhado, que o vidro deforma
SamplerState liso : register(s0);
static const float TAU = 6.2831853, OLHO = 1400;

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 2 ? 3 : -1, i == 1 ? 3 : -1, 0, 1); }
float3 gira(float3 v, float yaw, float pitch) {
    float s = sin(yaw), c = cos(yaw);
    v = float3(c * v.x - s * v.z, v.y, s * v.x + c * v.z);
    s = sin(pitch); c = cos(pitch);
    return float3(v.x, c * v.y - s * v.z, s * v.y + c * v.z);
}
float4 sobre(float4 a, float4 b) { return a + b * (1 - a.a); }
// O ambiente que o metal reflete: ceu claro, uma linha escura no horizonte e um chao quente.
float3 ambiente(float3 r, float3 cor) {
    float y = r.y + 0.10 * sin(r.x * 3.2 + A.w * 0.45) + 0.05 * sin(r.x * 9 - A.w * 0.3);
    float3 ceu = lerp(cor, lerp(cor, 1, 0.8), smoothstep(0.05, 0.75, -y));
    float3 chao = lerp(cor * 0.16, cor * 1.05, smoothstep(0.02, 0.8, y));
    return lerp(ceu, chao, smoothstep(-0.03, 0.05, y - 0.12));
}
// Os dois lados da faixa: o de tras passa por baixo do nome.
void voltas(float2 p, out float4 perto, out float4 longe) {
    perto = longe = 0;
    float y = -0.235 - 0.03 * sin(A.w * 0.31);
    float3 o = gira(float3(0, 0, -OLHO), 0, y), d = gira(float3(p, OLHO), 0, y);
    float roda = 0.045 * sin(A.w * 0.23), cr = cos(roda), sr = sin(roda);
    o.xy = float2(cr * o.x - sr * o.y, sr * o.x + cr * o.y); d.xy = float2(cr * d.x - sr * d.y, sr * d.x + cr * d.y);
    float a = dot(d.xz, d.xz), b = dot(o.xz, d.xz), c = dot(o.xz, o.xz) - C.x * C.x, k = b * b - a * c;
    if (k <= 0) return;
    k = sqrt(k);
    [unroll] for (int i = 0; i < 2; i++) {
        float3 h = o + d * ((i == 0 ? -b - k : -b + k) / a);
        float v = h.y / C.y * 0.5 + 0.5;
        if (v < 0 || v > 1) continue;
        float u = atan2(h.x, -h.z) / TAU * C.z + A.w * 0.022 * C.z;
        // A textura se repete: a posicao volta para dentro dela.
        float t = letras.SampleLevel(liso, float2(frac(u), v), 0).a;
        float fundo = i == 0 ? 0.72 + 0.28 * saturate(-h.z / C.x) : 0.42;
        float4 cor = float4(faixa.rgb * fundo, 1) * t * (i == 0 ? 1 : 0.75);
        if (i == 0) perto = cor; else longe = cor;
    }
}
// O campo: distancia da beirada, e para onde a superficie aponta.
float3 amostra(float2 q) {
    float2 fora = max(abs(q) - B.xy, 0);
    float3 v = campo.SampleLevel(liso, saturate(q / B.xy * 0.5 + 0.5), 0).rgb * 2 - 1;
    return float3(v.r * B.z - length(fora), v.gb);
}
float3 atras(float2 p) { return mesa.SampleLevel(liso, (p * A.z + A.xy) / E.zw, 0).rgb; }
float acaso(float2 p) { return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453); }
float ruido(float2 p) {
    float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
    return lerp(lerp(acaso(i), acaso(i + float2(1, 0)), f.x), lerp(acaso(i + float2(0, 1)), acaso(i + float2(1, 1)), f.x), f.y);
}
// O Neon, a Chama e o Cromado partem do View Bar, de jefimdev; o vidro por dentro deles e daqui.
// Ele mede em um quadro de 1600 x 480 pixels: MEDIDA e o tamanho desse quadro aqui.
static const float2 MEDIDA = float2(907, 272);
static const float PX = 1.764;
// O rastro de calor: sobe de um lado do nome e desce do outro. Devolve cor e quanto cobre.
float4 chamas(float2 q) {
    float2 uv = q / MEDIDA + 0.5;
    float lado1 = clamp(sin(uv.x * 4.4 + A.w * 0.32) * 2.6, -1, 1), h = 0;
    float lambe = (lado1 > 0 ? 0.78 : 1) * (0.65 + 0.7 * ruido(float2(uv.x * 16, A.w * 0.9)) + 0.25 * D.z);
    [loop] for (int i = 0; i < 48; i++) {
        float s = i / 48.0, e = amostra(q - float2(0.05 * s * s * sin(A.w * 0.5 + uv.y * 3), lado1 * s * 0.34 * lambe) * MEDIDA).x * PX;
        // O quanto entrou na letra acerta o rastro entre um passo e outro: sem isso ele sai em degraus.
        h = max(h, smoothstep(-4, 3, e) * (1 - s + clamp(e, 0, 3.4 * lambe) / (163 * lambe)));
    }
    h = saturate(h * (0.94 + 0.12 * ruido(uv * 9 + A.w)));
    float3 palido = lerp(frente.rgb, 1, 0.72), quente = lerp(lado.rgb, 1, 0.08) * 1.25;
    float3 c = frente.rgb * smoothstep(0, 0.32, h);
    c = lerp(c, palido, smoothstep(0.30, 0.52, h));
    c = lerp(c, quente, smoothstep(0.52, 0.68, h));
    c = lerp(c, quente * 0.12, smoothstep(0.76, 0.98, h));
    return float4(c, smoothstep(0.02, 0.5, h));
}
float4 luz(float3 c, float cobre) { c = saturate(c); return float4(c, saturate(max(cobre, max(c.r, max(c.g, c.b))))); }
// O nome. `longe` e a volta de tras da faixa: o vidro tambem deforma ela.
float4 nome(float2 p, float2 centro) {
    float3 o = gira(float3(0, 0, -OLHO), D.x, D.y), d = gira(float3(p, OLHO), D.x, D.y);
    float2 q = (o - d * (o.z / d.z)).xy;
    float aa = 0.75 / A.z;
    float3 s = amostra(q);
    float cobre = smoothstep(-aa, aa, s.x);
    int estilo = (int)(B.w + 0.5);
    float2 n = s.yz;
    float nz = sqrt(saturate(1 - dot(n, n))), beira = pow(1 - nz, 2.6), d1 = s.x * PX;
    float3 claro = lerp(frente.rgb, 1, 0.45);
    float2 torce = -n * pow(1 - nz, 1.3) * 34;
    if (estilo == 2) {
        // Neon: o contorno aceso, com calor passando pelas bordas de cima, em um tubo de vidro escuro.
        float2 uv = q / MEDIDA + 0.5, passo = float2(A.w * 0.35, -A.w * 0.5);
        float calor = saturate(saturate(0.35 - n.y * 1.1) * smoothstep(0.42, 0.72, ruido(uv * float2(5, 2.5) + passo)) * (1 + D.z)), sobe = 0;
        [loop] for (int k = 1; k <= 16; k++) {
            float e = amostra(q + float2(0, k * 0.0065 * MEDIDA.y)).x * PX;
            sobe = max(sobe, exp(-e * e / 60) * (1 - k / 17.0) * smoothstep(0.45, 0.75, ruido((uv + float2(0, k * 0.0065)) * float2(5, 2.5) + passo)));
        }
        float miolo = exp(-d1 * d1 / 14), halo = exp(-abs(d1) / (10 + 16 * D.z)) * (d1 < 0 ? 1 : 0.4);
        float3 morno = lerp(lado.rgb * 1.2, float3(1, 0.95, 0.75), 0.45);
        float3 c = frente.rgb * halo * (0.75 + 0.5 * D.z) + lerp(frente.rgb * 1.25 + 0.12, morno, calor) * miolo * 1.25 + frente.rgb * sobe * 0.55;
        c += (atras(p + torce) * 0.45 + frente.rgb * 0.05 + beira * claro * 0.12) * cobre;
        return luz(c, smoothstep(-1, 2, d1) * 0.88);
    }
    if (estilo == 4) {
        // Chama: o fogo passa por tras da letra de vidro, que entorta ele.
        float4 fora = chamas(q + torce * 0.9 * cobre);
        float3 dentro = fora.rgb * fora.a * 0.62 + atras(p + torce) * 0.35 * (1 - fora.a) + frente.rgb * 0.13;
        // Linguas de fogo presas no vidro, subindo.
        float2 uv = (q + torce * 0.7) / MEDIDA + 0.5;
        float k = ruido(uv * float2(26, 5) + float2(1.6 * ruido(uv * 9 + A.w * 0.3), A.w * 0.8)) * 0.65 + ruido(uv * float2(48, 11) + float2(0, A.w * 1.5)) * 0.35;
        k *= 0.72 + 0.55 * saturate(0.5 + q.y / 90) + 0.2 * D.z;
        dentro += lerp(lado.rgb * 1.1, lerp(frente.rgb, 1, 0.35), smoothstep(0.50, 0.78, k)) * smoothstep(0.38, 0.72, k) * 0.58;
        dentro += beira * claro * 0.45 + pow(saturate(dot(n, normalize(float2(0.35, 1)))), 2.2) * lado.rgb * 0.45;
        dentro += smoothstep(0.50, 0.74, -n.y * (1 + nz) - n.x * 0.5) * 0.16;
        float3 c = lerp(fora.rgb * fora.a, dentro, smoothstep(1, 5, d1));
        c += lerp(frente.rgb, 1, 0.72) * exp(-d1 * d1 / 9) * 0.95 + frente.rgb * exp(-abs(d1) / 15) * 0.35 * (1 + D.z);
        return luz(c, max(fora.a, smoothstep(-1, 2, d1)));
    }
    // A espessura: o corpo desce para tras, com a luz sumindo no fundo.
    const float2 desce = estilo == 1 ? float2(8.5 - D.x * 16, 13.0) : float2(3.2 - D.x * 16, 11.5);
    float corpo = 0, fundura = 0;
    [loop] for (int i = 1; i <= 14; i++) {
        float a = smoothstep(-aa * 1.6, aa * 1.6, amostra(q - desce * i / 14.0).x);
        corpo = max(corpo, a); fundura = max(fundura, a * (1 - i / 15.0));
    }
    float2 r = n * (1 + nz) + float2(D.x * 1.4 + 0.10 * sin(A.w * 0.4), D.y + 0.06 * cos(A.w * 0.33));
    float janela = smoothstep(0.50, 0.74, -r.y - r.x * 0.35) * smoothstep(1.62, 1.22, -r.y);
    float brilho = pow(saturate(1 - length(r - float2(-0.42 + 0.1 * sin(A.w * 0.6), -0.80))), 7);
    float3 c, ladoCor = lerp(lado.rgb * 0.30, lerp(lado.rgb, 1, 0.30), fundura);
    float aura = 0.30;
    if (estilo == 0) {
        // Vidro liquido: o que esta atras entorta na beirada, com as cores se separando.
        float3 v = float3(atras(p + torce * 1.18).r, atras(p + torce).g, atras(p + torce * 0.82).b);
        float4 perto, volta; voltas(p + torce - centro, perto, volta);
        if (C.w > 0) v = v * (1 - volta.a * 0.5) + volta.rgb * 0.45;
        c = v * 0.85 + lerp(frente.rgb, 1, 0.12) * lerp(1.0, 0.52, smoothstep(-0.8, 0.5, n.y));
        // A luz entra por cima e se junta embaixo, do outro lado.
        c += lerp(lado.rgb, claro, 0.55) * pow(saturate(dot(n, normalize(float2(0.35, 1)))), 2.2) * 0.62;
        float3 iris = 0.5 + 0.5 * cos(TAU * (beira * 0.9 + q.x * 0.0016 + A.w * 0.03 + float3(0, 0.33, 0.67)));
        c += beira * lerp(claro, iris, 0.42) * 0.85;
        c += janela * 0.55 + brilho * 1.2;
        ladoCor = lerp(ladoCor, atras(p) * 0.8 + lado.rgb * 0.22, 0.42) + claro * pow(fundura, 8) * 0.35;
        aura = 0.24;
    } else if (estilo == 1) {
        float t1 = r.y + r.x * 0.2, tira = smoothstep(0.50, 0.56, t1) * smoothstep(0.82, 0.74, t1);
        float chave = smoothstep(0.42, 0.60, -r.y - r.x * 0.35) * smoothstep(1.50, 1.05, -r.y);
        c = lerp(frente.rgb * 0.42, frente.rgb * 1.08, saturate(0.62 - r.y * 0.55));
        c += chave * 0.72 + tira * lerp(frente.rgb, 1, 0.5) * 0.4 + pow(1 - nz, 2.2) * lerp(lado.rgb, 1, 0.3) * 0.75;
        c += pow(saturate(1 - length(r - float2(-0.35 + 0.1 * sin(A.w * 0.7), -0.72))), 9) * 1.6;
        ladoCor = lerp(lado.rgb * 0.35, lerp(lado.rgb, 1, 0.35), fundura);
        aura = 0.36;
    } else {
        c = frente.rgb * (0.80 + 0.30 * saturate(-n.y * 0.6 + nz * 0.5)) + brilho * 0.25;
    }
    // Uma sombra macia solta o nome do fundo; o brilho dele segue a musica.
    float sombra = exp(-max(-amostra(q - desce - float2(2, 7)).x, 0) / 9) * 0.55;
    float3 halo = frente.rgb * exp(-max(-s.x, 0) / 13) * aura * (0.8 + 0.9 * D.z);
    float4 f = float4(saturate(c), 1) * cobre;
    float4 baixo = sobre(float4(ladoCor, 1) * corpo, float4(halo, max(sombra, max(halo.r, max(halo.g, halo.b)) * 0.35)));
    return sobre(f, baixo);
}
float4 esferas(float2 p) {
    float4 c = 0;
    [unroll] for (int i = 0; i < 4; i++) {
        float a = A.w * (0.10 + 0.015 * i) + i * 1.7 + 0.5;
        float2 o = float2(cos(a) * 425, sin(a) * 112 + 6 * sin(A.w * 0.8 + i * 2));
        float r = (7 + 2.2 * i + 3 * sin(a)) * (1 + 0.15 * D.z);
        float2 q = (p - o) / r;
        float l = length(q), borda = 1 / (r * A.z);
        float3 n = float3(q, sqrt(saturate(1 - l * l)));
        float3 k = ambiente(2 * n.z * n - float3(0, 0, 1), i % 2 ? lado.rgb : frente.rgb) * 0.75;
        k += pow(saturate(dot(n, normalize(float3(-0.45, -0.6, 0.65)))), 40);
        float4 e = float4(k, 1) * smoothstep(1 + borda, 1 - borda, l);
        float g = exp(-max(l - 1, 0) * 1.9) * 0.34;
        c = sobre(sobre(e, float4(frente.rgb * g, g * 0.3)), c);
    }
    return c;
}
float4 ps_nome(float4 pos : SV_Position) : SV_Target {
    float2 p = (pos.xy - A.xy) / A.z, q = p - float2(0, E.x);
    float4 perto = 0, longe = 0, c;
    if (C.w > 0) voltas(q, perto, longe);
    c = sobre(nome(p, float2(0, E.x)), longe);
    c = sobre(perto, c);
    if (E.y > 0) c = sobre(esferas(q), c);
    return c * D.w;
}
// A capa: uma placa com espessura, que balanca de leve.
float placa(float2 q, float m, float r) { float2 d = abs(q) - m + r; return r - length(max(d, 0)) - min(max(d.x, d.y), 0); }
float4 ps_capa(float4 pos : SV_Position) : SV_Target {
    float2 p = (pos.xy - A.xy) / A.z;
    float3 o = gira(float3(0, 0, -OLHO * 0.35), D.x, D.y), d = gira(float3(p, OLHO * 0.35), D.x, D.y);
    float aa = 0.8 / A.z;
    float2 q = (o - d * (o.z / d.z)).xy;
    float cobre = smoothstep(-aa, aa, placa(q, B.x, 9));
    float4 lados = 0;
    [loop] for (int i = 1; i <= 16; i++) {
        float2 k = (o + d * ((i - o.z) / d.z)).xy;
        float a = smoothstep(-aa, aa, placa(k, B.x, 9));
        if (a > lados.a) lados = float4(lerp(frente.rgb, 1, 0.25) * (0.98 - 0.022 * i), 1) * a;
    }
    float3 c = letras.SampleLevel(liso, saturate(q / B.x * 0.5 + 0.5), 0).rgb;
    float faixaDeLuz = q.x + q.y * 0.6 - (frac(A.w * 0.09) * 6 - 3) * B.x;
    c += exp(-faixaDeLuz * faixaDeLuz / 260) * 0.16;
    float sombra = saturate(1 + placa(p - float2(3, 8), B.x, 14) / 16) * 0.45;
    return sobre(sobre(float4(c, 1) * cobre, lados), float4(0, 0, 0, sombra)) * D.w;
}
// Copia uma camada pronta para o lugar dela.
float4 ps_cola(float4 pos : SV_Position) : SV_Target { return letras.Load(int3(pos.xy - A.xy, 0)) * D.w; }
