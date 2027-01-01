// Vetro liquido: un solo passaggio. La sagoma è un campo di distanze, quindi pillola, gocce e
// bordo dello schermo si fondono come un liquido; il contenuto passa attraverso la stessa rifrazione.
cbuffer K : register(b0) {
    float4 misc;     // di quanto va spostata la x, quante bolle, scala, tempo
    float4 corpo;    // cx, cy, mezza larghezza, mezza altezza
    float4 forma;    // raggio, k bordo superiore, quanto il corpo sporge sopra lo schermo, intensità ombra
    float4 collo;    // x, y in basso, raggio, k fusione
    float4 sfondo;   // ox, oy, 1/larghezza, 1/altezza
    float4 aspetto;  // dissolvenza sfondo, luminosità, 1 = fumé, 1 = sfondo disponibile
    float4 accento;  // rgb, alone
    float4 cursore;  // x, y, luce, spinta pressione
    float4 onde[4];  // x, y, t 0..1, forza
    float4 bande[2]; // 5 bande, ampiezza onda sul bordo, -, -
    float4 lobo_a;   // rgb, alfa
    float4 lobo_b;
    float4 pannello; // rivelazione 0..1, transizione scheda 0..1, direzione, y sotto l'intestazione
    float4 compatto; // alfa, sfocatura, scala, -
    float4 chiama;   // rgb, forza: qualcuno aspetta una risposta
    float4 tela;     // dal disegno alle tele: per quanto moltiplicare (x, y) e quanto aggiungere
    float4 bolle[6]; // x, y, raggio, k fusione
};
Texture2D soft0 : register(t0);
Texture2D sharp0 : register(t1);
Texture2D soft1 : register(t2);
Texture2D sharp1 : register(t3);
Texture2D hub : register(t4);
Texture2D uscente : register(t5);
Texture2D compat : register(t6);
SamplerState lin : register(s0);

struct VO { float4 pos : SV_Position; };
VO vs(uint id : SV_VertexID) {
    VO o;
    float2 t = float2((id << 1) & 2, id & 2);
    o.pos = float4(t * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

// Minimo morbido polinomiale di Inigo Quilez, https://iquilezles.org/articles/smin/index.htm
float smin(float a, float b, float k) {
    if (k < 0.01) return min(a, b);
    float h = max(k - abs(a - b), 0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Rettangolo con angoli a curvatura continua
float squadra(float2 p, float2 h, float r) {
    r = min(r, min(h.x, h.y));
    float2 q = abs(p) - h + r;
    float2 m = max(q, 0.0001);
    float n = lerp(2.0, 2.7, saturate((min(h.x, h.y) - r) / 30.0));
    float l = pow(pow(m.x, n) + pow(m.y, n), 1.0 / n);
    return min(max(q.x, q.y), 0) + l - r;
}

float banda(float x) {
    float s = 0;
    float v[5] = { bande[0].x, bande[0].y, bande[0].z, bande[0].w, bande[1].x };
    [unroll] for (int i = 0; i < 5; i++) {
        float d = (x - (i - 2) * 0.42) * 3.1;
        s += v[i] * exp(-d * d);
    }
    return s;
}

float campo(float2 p) {
    float2 q = p - corpo.xy;
    float d = squadra(q, corpo.zw, forma.x);
    if (bande[1].y > 0.01) {
        float giu = saturate(q.y / corpo.w);
        d -= bande[1].y * banda(q.x / corpo.z) * giu * giu;
    }
    [loop] for (int i = 0; i < (int)misc.y; i++) d = smin(d, length(p - bolle[i].xy) - bolle[i].z, bolle[i].w);
    if (collo.z > -8.0 && collo.w > 0.0) {
        float2 c = p - float2(collo.x, clamp(p.y, -20, collo.y));
        // Il bordo dello schermo conta solo attorno al collo, e si ritira prima di sparire: niente ombre tagliate
        float via = max(-collo.z, 0) * 3.0;
        float orlo = p.y + 3.0 + via + max(abs(c.x) - 36.0, 0) * 0.4;
        float g = smin(length(c) - collo.z + via, orlo, collo.w * 1.3);
        d = smin(d, g, collo.w);
    }
    if (forma.y > 0.01) d = smin(d, p.y, forma.y);
    return d;
}

// Interleaved gradient noise di Jorge Jimenez: toglie le bande dalle sfumature
float rumore(float2 p) { return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))); }

float3 dietro(float2 p, float nitido) {
    float2 uv = (p - sfondo.xy) * sfondo.zw;
    float3 a = lerp(soft0.SampleLevel(lin, uv, 0).rgb, sharp0.SampleLevel(lin, uv, 0).rgb, nitido);
    if (aspetto.x < 0.995) {
        float3 b = lerp(soft1.SampleLevel(lin, uv, 0).rgb, sharp1.SampleLevel(lin, uv, 0).rgb, nitido);
        a = lerp(b, a, aspetto.x);
    }
    return a;
}

float4 leggi(Texture2D t, float2 p, float raggio) {
    float2 q = p * tela.xy + tela.zw;
    if (raggio < 0.35) return t.SampleLevel(lin, q, 0);
    float4 s = t.SampleLevel(lin, q, 0) * 0.16;
    [unroll] for (int i = 0; i < 12; i++) {
        float a = i * 2.39996;
        float r = sqrt((i + 0.7) / 12.0) * raggio;
        s += t.SampleLevel(lin, q + float2(cos(a), sin(a)) * r * tela.xy, 0) * 0.07;
    }
    return s;
}

float4 sopra(float4 davanti, float4 base) { return davanti + base * (1 - davanti.a); }

float4 ps(VO i) : SV_Target {
    float2 p = i.pos.xy / misc.z + float2(misc.x, 0);
    float bordo = 1.0 / misc.z;

    // Onde dei clic: spostano davvero ciò che si vede attraverso il vetro
    float2 spinta = 0;
    float cresta = 0;
    [unroll] for (int k = 0; k < 4; k++) {
        float t = onde[k].z;
        if (t < 1.0 && onde[k].w > 0) {
            float2 v = p - onde[k].xy;
            float r = max(length(v), 0.5);
            float fronte = (1 - pow(1 - t, 2.2)) * 190.0;
            float x = (r - fronte) / 15.0;
            float w = exp(-x * x) * pow(1 - t, 1.5) * onde[k].w * smoothstep(0, 0.08, t);
            float s = sin((r - fronte) * 0.24 + 1.2);
            spinta += v / r * s * w * 6.5;
            cresta += s * w;
        }
    }

    float d = campo(p);
    float copertura = saturate(0.5 - d * misc.z);

    // Ombra: morbida in basso, stretta al contatto. Più l'alone di accento.
    float dl = campo(p - float2(0, 6));
    float amb = pow(saturate(1 - max(dl, 0) / 24.0), 3) * 0.42;
    float cont = pow(saturate(1 - max(d, 0) / 5.0), 2) * 0.16;
    float ombra = saturate(amb + cont) * forma.w;
    float4 fuori = float4(0, 0, 0.012 * ombra, ombra);
    if (accento.w > 0.01) {
        float x = (p.x - corpo.x) / corpo.z;
        float g = exp(-max(d, 0) / 6.5) * accento.w * saturate((p.y - corpo.y) / corpo.w * 0.7 + 0.5) * (0.25 + banda(x));
        g = saturate(g) * saturate(1 - max(d, 0) / 26.0);
        fuori = float4(fuori.rgb * (1 - g) + accento.rgb * g, max(fuori.a, g * 0.75));
    }
    if (chiama.w > 0.004) {
        // Solo attorno a pillola e bolla: attaccato in alto il campo segue tutto il bordo dello schermo
        float vicini = squadra(p - corpo.xy, corpo.zw, forma.x);
        [loop] for (int i = 0; i < (int)misc.y; i++) vicini = min(vicini, length(p - bolle[i].xy) - bolle[i].z);
        float o = max(d, 0);
        float g = (0.62 * exp(-o / 3.2) + 0.38 * exp(-o / 9.0)) * saturate(1 - o / 26.0) * saturate(1 - max(vicini, 0) / 26.0);
        g *= chiama.w * 0.80;
        fuori = float4(fuori.rgb * (1 - g) + chiama.rgb * g, max(fuori.a, g));
    }
    // Icona e numerino delle bolle stanno sopra il vetro, come un adesivo: né ritagliati né attraversati dal bordo
    float4 adesivo = 0;
    bool su_bolla = false;
    if (compatto.x > 0.004) {
        [loop] for (int i = 0; i < (int)misc.y; i++) su_bolla = su_bolla || length(p - bolle[i].xy) < bolle[i].z + 7.0;
    }
    if (su_bolla) adesivo = leggi(compat, corpo.xy + (p - corpo.xy) / compatto.z, compatto.y) * compatto.x;
    if (copertura <= 0) return sopra(adesivo, fuori);

    // Normale del bordo e profondità dentro la lente
    float e = 0.8;
    float2 n = float2(campo(p + float2(e, 0)) - campo(p - float2(e, 0)),
                      campo(p + float2(0, e)) - campo(p - float2(0, e)));
    n /= max(length(n), 1e-3);
    float dentro = max(-d, 0);
    float lente = max(min(20.0, corpo.w * 0.92), 6.0);
    float pend = 1 - saturate(dentro / lente);
    float curva = 1 - sqrt(max(1 - pend * pend, 0));

    float3 c;
    bool fume = aspetto.z > 0.5;
    if (aspetto.w > 0.5) {
        float2 tira = n * curva * 26.0;
        float nit = pend * 0.8;
        // Dispersione: ogni colore piega un po' di più
        c.r = dietro(p - tira * 0.94 + spinta * 1.6, nit).r;
        c.g = dietro(p - tira * 1.04 + spinta * 1.8, nit).g;
        c.b = dietro(p - tira * 1.16 + spinta * 2.0, nit).b;
    } else {
        c = float3(0.13, 0.12, 0.20);
    }
    float chiaro = saturate((aspetto.y - 0.44) / 0.40);
    float grigio = dot(c, float3(0.299, 0.587, 0.114));
    c = saturate(grigio + (c - grigio) * 1.28);
    float3 velo = fume ? float3(0.050, 0.045, 0.085) : float3(0.075, 0.085, 0.15);
    float va = fume ? 0.46 + 0.16 * chiaro : 0.20 + 0.40 * chiaro;
    c = c * (fume ? 0.90 : 0.96) + (fume ? 0.035 : 0.065);
    c = lerp(c, velo, va * (1 - 0.45 * pend));

    // Bagliori della copertina che respirano nel vetro
    float2 mezza = corpo.zw;
    float2 la = (p - corpo.xy - float2(-0.55 + 0.05 * cos(misc.w * 0.45), -0.30) * mezza) / (mezza * float2(0.85, 1.5));
    float2 lb = (p - corpo.xy - float2(0.45 + 0.05 * sin(misc.w * 0.35), 0.55) * mezza) / (mezza * float2(0.80, 1.4));
    c = lerp(c, lobo_a.rgb, lobo_a.a * exp(-dot(la, la) * 1.7));
    c = lerp(c, lobo_b.rgb, lobo_b.a * exp(-dot(lb, lb) * 1.7));

    // Luce dall'alto
    float alto = corpo.y - corpo.w + forma.z;
    float su = saturate((p.y - alto) / (2 * corpo.w - forma.z));
    c += 0.050 * pow(1 - su, 2.0);
    c *= 1 - 0.07 * su;
    c += max(cresta, cresta * 0.35) * 0.085;

    // Riflesso morbido che segue il cursore
    float2 vc = p - cursore.xy;
    float dc2 = dot(vc, vc);
    c += cursore.z * 0.055 * exp(-dc2 / 5200.0);

    // Contenuto
    float2 pc = p + spinta * 0.10;
    float4 cont4 = 0;
    if (compatto.x > 0.004 && !su_bolla) {
        float2 pk = corpo.xy + (pc - corpo.xy) / compatto.z;
        cont4 = leggi(compat, pk, compatto.y) * compatto.x;
    }
    if (pannello.x > 0.004) {
        float riga = saturate((p.y - alto) / 238.0);
        float ri = smoothstep(0, 1, saturate(pannello.x * 1.55 - riga * 0.55));
        float2 ph = pc + float2(0, (1 - ri) * 13.0);
        float4 h;
        if (p.y < pannello.w || pannello.y > 0.995) {
            h = leggi(hub, ph, (1 - ri) * 8.0) * ri;
        } else {
            // Cambio scheda: il contenuto scorre a onda, prima il lato da cui arriva
            float xn = saturate((p.x - corpo.x) / (2 * corpo.z) + 0.5);
            float lato = pannello.z > 0 ? 1 - xn : xn;
            float te = smoothstep(0, 1, saturate(pannello.y * 1.5 - lato * 0.5));
            float ent = saturate(te * 1.7 - 0.7);
            float usc = saturate(1 - te * 2.1);
            float4 a = leggi(uscente, ph + float2(pannello.z * te * 60.0, 0), te * 9.0) * usc;
            float4 b = leggi(hub, ph - float2(pannello.z * (1 - te) * 52.0, 0), (1 - te) * 8.0) * ent;
            h = sopra(b, a) * ri;
        }
        cont4 = sopra(h, cont4);
    }
    c = c * (1 - cont4.a) + cont4.rgb;

    // Bordo: due luci opposte, più quella del cursore
    float filo = saturate(1.6 - dentro / bordo * 1.0) ;
    float luce = pow(saturate(dot(n, normalize(float2(-0.50, -0.86)))), 1.7);
    float contro = pow(saturate(dot(n, normalize(float2(0.55, 0.83)))), 2.4);
    float rim = 0.13 + 0.62 * luce + 0.40 * contro;
    float3 tinta = lerp(float3(1, 1, 1), accento.rgb, 0.18 + 0.20 * contro);
    c = lerp(c, tinta, filo * rim);
    c += exp(-dentro / 2.8) * (0.15 * luce + 0.10 * contro);
    float3 iride = 0.5 + 0.5 * cos(6.2831 * (float3(0, 0.33, 0.67) + dot(n, float2(0.55, 0.35)) + 0.12));
    c += iride * exp(-abs(dentro - 3.4) / 1.7) * 0.050;
    float vicino = cursore.z * exp(-dc2 / 6400.0);
    c += lerp(float3(1, 1, 1), accento.rgb, 0.35) * vicino * (filo * 0.55 + exp(-dentro / 3.2) * 0.16);

    // La luce di chi aspetta corre lungo tutto il bordo ed entra appena nel vetro
    if (chiama.w > 0.004) {
        c = lerp(c, chiama.rgb, filo * 0.85 * chiama.w);
        c += chiama.rgb * exp(-dentro / 4.5) * 0.26 * chiama.w;
    }

    c = saturate(c + (rumore(i.pos.xy) - 0.5) / 255.0);
    return sopra(adesivo, float4(c * copertura, copertura) + fuori * (1 - copertura));
}
