// Liquid Glass, Blur und fließende Übergänge für den Mauszeiger: ein Zusatz für KWin.
//
// Ein Cursor-Bild mit einer Marke aus src/xcursor.rs (vier fast unsichtbare Punkte oben links) ist aus Glas oder Blur. Hier wird
// der Hintergrund darunter kopiert und in der Form des Cursors gebogen oder verwischt. Alle anderen aus dem Cursor-Design sind
// gewöhnliche Cursor: Die malt KWin selbst, nur während sie ineinander fließen oder sich dem Hintergrund anpassen übernimmt der Zusatz.
//
// SPDX-License-Identifier: GPL-2.0-or-later
#include <core/graphicsbufferview.h>
#include <core/rendertarget.h>
#include <core/renderviewport.h>
#include <cursor.h>
#include <cursorsource.h>
#include <effect/effect.h>
#include <effect/effecthandler.h>
#include <opengl/eglcontext.h>
#include <opengl/glframebuffer.h>
#include <opengl/glshader.h>
#include <opengl/glshadermanager.h>
#include <opengl/gltexture.h>
#include <opengl/glvertexbuffer.h>
#include <scene/cursoritem.h>
#include <scene/scene.h>
#include <scene/workspacescene.h>
#include <wayland/surface.h>

#include <QFile>
#include <QFileSystemWatcher>
#include <QHash>
#include <QStandardPaths>
#include <chrono>
#include <cmath>
#include <span>

namespace KWin
{

static const char *s_ecken = R"(#version 140
in vec4 position;
out vec2 ort;
out vec2 p;
uniform mat4 mvp;
uniform vec2 flaeche;
uniform vec2 punkt;  // der Klickpunkt im Kasten
uniform vec4 dehnung; // macht Dehnung und Druck rückgängig
uniform vec4 lage;   // Klickpunkt im Cursor-Bild und dessen Größe
void main()
{
    p = position.xy * flaeche;
    vec2 v = p - punkt;
    ort = (vec2(dot(dehnung.xy, v), dot(dehnung.zw, v)) + lage.xy) / lage.zw;
    gl_Position = mvp * vec4(p, 0., 1.);
}
)";

static const char *s_ganz = R"(#version 140
in vec4 position;
out vec2 ort;
void main()
{
    ort = position.xy;
    gl_Position = vec4(position.xy * 2. - 1., 0., 1.);
}
)";

// Mischt zwei Formen zu einer: den Abstand zum Rand, nicht die Bilder. So verformt sich der Umriss, statt zu überblenden.
// Alles steht relativ zum Klickpunkt, und der Schwerpunkt wandert mit, damit sich beide immer überlappen.
static const char *s_mischen = R"(#version 140
uniform sampler2D formA;
uniform sampler2D bildA;
uniform sampler2D kraftA;
uniform sampler2D formB;
uniform sampler2D bildB;
uniform sampler2D kraftB;
uniform sampler2D profilA;
uniform sampler2D profilB;
uniform vec4 lageA;
uniform vec4 lageB;
uniform vec4 feinA;
uniform vec4 feinB;
uniform vec2 mitteA;
uniform vec2 mitteB;
uniform vec4 feld; // Ecke und Größe der Mischung
uniform float e;
uniform float mass;
uniform float tief; // wie dick die dünnere der beiden ist
uniform int was;
in vec2 ort;
out vec4 fragColor;

float weg(sampler2D f, vec2 q, vec4 lage, vec4 fein)
{
    vec2 o = (q + lage.xy) / lage.zw * fein.xy - fein.zw;
    vec2 g = clamp(o, vec2(.004), vec2(.996));
    return texture(f, g).r + length((o - g) * lage.zw / fein.xy);
}
vec2 neigung(sampler2D f, vec2 q, vec4 lage, vec4 fein)
{
    vec2 o = (q + lage.xy) / lage.zw * fein.xy - fein.zw;
    return any(greaterThan(abs(o - .5), vec2(.5))) ? vec2(0.) : texture(f, o).gb;
}

void main()
{
    vec2 c = feld.xy + ort * feld.zw - mix(mitteA, mitteB, e);
    vec2 a = c + mitteA, b = c + mitteB;
    // Unterwegs weich gemittelt, so fließt der Umriss ohne Zacken
    float weit = .4 + 9. * e * (1. - e) * mass;
    float da = 0., db = 0., s = 0.;
    vec2 ga = vec2(0.), gb = vec2(0.);
    for (int i = 0; i < 14; ++i) {
        float w = float(i) * 2.39996;
        vec2 v = sqrt((float(i) + .5) / 14.) * weit * vec2(cos(w), sin(w));
        float x = weg(formA, a + v, lageA, feinA), y = weg(formB, b + v, lageB, feinB);
        da += x, db += y, ga += v * x, gb += v * y, s += dot(v, v) / 2.;
    }
    da /= 14., db /= 14., ga /= s, gb /= s;
    // Zwei dünne Formen lägen unterwegs so weit auseinander, dass nichts übrig bliebe
    float d = mix(da, db, e) - 4. * e * (1. - e) * clamp(3.6 * mass - tief, 0., 2.4 * mass);
    float anfang = 1. - smoothstep(0., .3, e), ende = smoothstep(.65, 1., e);
    if (was == 0) {
        vec2 g = mix(ga, gb, e);
        vec2 n = -g / max(length(g), .001) * (1. - clamp(-d / (5.5 * mass), 0., 1.));
        fragColor = vec4(d, n * (1. - anfang - ende) + neigung(formA, a, lageA, feinA) * anfang + neigung(formB, b, lageB, feinB) * ende, 0.);
        return;
    }
    // Feinheiten wie Finger nur am Anfang und am Ende, von dort, wo der Abstand zum Rand derselbe ist. Dazwischen die mittlere Farbe je Abstand.
    a = (a + clamp(d - da, -14. * mass, 14. * mass) * ga + lageA.xy) / lageA.zw;
    b = (b + clamp(d - db, -14. * mass, 14. * mass) * gb + lageB.xy) / lageB.zw;
    if (was == 1) {
        vec2 o = vec2((d + 28.) / 32., .5);
        fragColor = texture(bildA, a) * anfang + texture(bildB, b) * ende + mix(texture(profilA, o), texture(profilB, o), e) * (1. - anfang - ende);
    } else {
        fragColor = mix(texture(kraftA, a), texture(kraftB, b), e);
    }
}
)";

// Merkt sich, ob der Cursor gerade hell (1) oder dunkel (0) sein soll. Ein Punkt groß, mit weichem Wechsel.
static const char *s_messen = R"(#version 140
uniform sampler2D grund;
uniform sampler2D vorher;
uniform vec4 stelle; // Mitte und Ausdehnung
uniform float neu;
in vec2 ort;
out vec4 fragColor;
void main()
{
    float h = 0.;
    for (int i = 0; i < 64; ++i) {
        vec2 q = stelle.xy + ((vec2(float(i % 8), float(i / 8)) + .5) / 8. - .5) * stelle.zw;
        h += dot(texture(grund, vec2(q.x, 1. - q.y)).rgb, vec3(.2126, .7152, .0722));
    }
    float alt = texture(vorher, vec2(.5)).r;
    // Erst bei deutlichem Unterschied wechseln, sonst flackert er auf mittlerem Grau
    float ziel = neu > 1. ? step(h / 64., .5) : step(h / 64., alt > .5 ? .58 : .42);
    fragColor = vec4(mix(alt, ziel, min(neu, 1.)), 0., 0., 1.);
}
)";

// form: Abstand zum Rand in Punkten (innen negativ), Neigung des Tropfens (0 in der Mitte, Länge 1 am Rand, zeigt nach innen)
// bild: das Cursor-Bild, vormultipliziert. kraft: wie sehr der Stoff an dieser Stelle da ist, und der Schatten
static const char *s_glas = R"(#version 140
uniform sampler2D grund;
uniform sampler2D form;
uniform vec2 flaeche;
uniform vec4 fein; // vom ganzen Kasten zur form
uniform sampler2D bild;
uniform sampler2D kraft;
uniform vec4 regler; // Deckkraft, Brechung oder Unschärfe, Glanz, Rand
uniform float blur;
uniform float mass;
uniform sampler2D hellig;
uniform vec3 auto_; // an oder aus, Helligkeit der Füllung und des Randes
in vec2 ort;
in vec2 p;
out vec4 fragColor;

vec3 lies(vec2 q)
{
    q = clamp(q, vec2(.5), flaeche - .5) / flaeche;
    return texture(grund, vec2(q.x, 1. - q.y)).rgb;
}
float hell(vec3 c) { return dot(c, vec3(.2126, .7152, .0722)); }
// Füllung so hell oder dunkel wie gerade nötig, der Rand umgekehrt, der Farbton bleibt
vec3 angepasst(vec3 c)
{
    if (auto_.x < .5) {
        return c;
    }
    float h = hell(c), weit = auto_.z - auto_.y;
    float rand = abs(weit) > .15 ? clamp((h - auto_.y) / weit, 0., 1.) : 0.;
    float ziel = mix(min(auto_.y, .08), max(auto_.y, .94), texture(hellig, vec2(.5)).r);
    return clamp(c + mix(ziel, 1. - ziel, rand) - h, 0., 1.);
}

void main()
{
    if (blur < -.5) {
        vec4 b = texture(bild, ort);
        fragColor = vec4(angepasst(b.rgb / max(b.a, .001)) * b.a, b.a);
        return;
    }
    vec2 k = texture(kraft, ort).rg;
    vec2 ox = dFdx(ort), oy = dFdy(ort), px = dFdx(p), py = dFdy(p);
    float umfeld = hell((lies(p) + lies(p + vec2(7., 0.)) + lies(p - vec2(7., 0.)) + lies(p + vec2(0., 7.)) + lies(p - vec2(0., 7.))) / 5.);

    vec3 matt = vec3(0.);
    if (blur > .5) {
        // 32 Proben auf einer Spirale, innen dichter
        float weit = regler.y * 13. * mass;
        float drehung = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) * 6.283;
        float gewicht = 0.;
        for (int i = 0; i < 32; ++i) {
            float q = (float(i) + .5) / 32.;
            float w = exp(-2. * q);
            float winkel = float(i) * 2.39996 + drehung * .25;
            matt += w * lies(p + sqrt(q) * weit * vec2(cos(winkel), sin(winkel)));
            gewicht += w;
        }
        matt /= gewicht;
    }

    // 16 Proben je Punkt: Am Rand staucht das Glas den Hintergrund stark, mit einer Probe flimmert er dort
    vec4 summe = vec4(0.);
    float aussen = 0.;
    for (int i = 0; i < 16; ++i) {
        vec2 v = (vec2(float(i % 4), float(i / 4)) + .5) / 4. - .5;
        vec2 o = ort + v.x * ox + v.y * oy, q = p + v.x * px + v.y * py;
        vec4 f = texture(form, o * fein.xy - fein.zw);
        float innen = clamp(.5 - f.r * 2., 0., 1.);
        aussen += (1. - smoothstep(0., 1.1, abs(f.r))) * (1. - innen);
        if (innen <= 0.) {
            continue;
        }
        float m = min(length(f.gb), 1.);
        vec2 rein = f.gb / max(m, .001);
        float tief = -f.r;
        vec3 c = matt;
        if (blur < .5) {
            // Die Mitte vergrößert leicht, erst zum Rand hin biegt sich alles nach innen
            vec2 bug = rein * (m * .16 + pow(m, 3.) * .84) * 42. * regler.y * (1. - .27 * regler.y) * mass;
            c = vec3(lies(q + bug * .95).r, lies(q + bug).g, lies(q + bug * 1.05).b);
        }
        c = mix(vec3(hell(c)), c, 1.2);
        // Farbe und Rand aus dem Cursor-Bild, auch bei 100 % bleibt es getöntes Glas. Dort deckt die Füllung mit 0.4 und der Rand mit 0.85.
        vec4 b = texture(bild, o);
        float deckt = max(regler.x, .4 * auto_.x);
        c = mix(c, angepasst(b.rgb / max(b.a, .01)), .8 * mix(deckt, max(deckt, regler.w), smoothstep(.42, .8, b.a)) * smoothstep(.1, .35, b.a));
        // Auf Hellem ein Hauch Schatten zum Rand, auf Dunklem ein Hauch Licht: klar, aber überall zu sehen
        float saum = pow(m, 5.);
        c *= 1. - umfeld * (.07 + .33 * saum);
        c += (1. - umfeld) * (.16 + .24 * saum);
        // Hauchdünne Lichtkante, oben links am hellsten und gegenüber noch einmal
        float seite = dot(rein, normalize(vec2(.6, .8)));
        float glanz = .1 + .3 * (1. - umfeld) + (seite > 0. ? 1. : .65) * pow(abs(seite), 3.);
        float linie = 1. - smoothstep(.55, 1.35, tief / max(mass, .8));
        float schimmer = pow(m, 3.) * pow(max(seite, 0.), 3.) * .3;
        c = mix(c, vec3(1.), clamp((linie * glanz * 1.9 + schimmer) * regler.z, 0., 1.));
        summe += vec4(clamp(c, 0., 1.) * innen, innen);
    }
    summe /= 16.;
    float dunkel = max(k.g * (.42 + .1 * umfeld), aussen / 16. * (.3 + .4 * umfeld)) * (1. - summe.a);
    fragColor = vec4(summe.rgb, summe.a + dunkel) * k.r;
}
)";

// ---------------------------------------------------------------- Form

// Muss zu Stoff in src/xcursor.rs passen
constexpr int MARKEN[2][4] = {{1, 3, 2, 5}, {1, 4, 2, 5}};
constexpr int SAUM = 3; // so viel Platz braucht die fein gerechnete Form ringsum
constexpr float FUELLUNG = .4f * 255; // so deckt die Füllung im Cursor-Bild

// 0 Glas, 1 Blur, -1 ein gewöhnlicher Cursor
static int stoff(const QImage &b)
{
    if (b.width() < 4 || b.height() < 4 || !b.hasAlphaChannel()) {
        return -1;
    }
    for (int s = 0; s < 2; ++s) {
        bool gleich = true;
        for (int i = 0; i < 4; ++i) {
            gleich &= qAlpha(b.pixel(i, 0)) == MARKEN[s][i];
        }
        if (gleich) {
            return s;
        }
    }
    return -1;
}

struct Raster
{
    int b, h;
    std::vector<float> v;
    Raster(int b, int h, float w = 0) : b(b), h(h), v(size_t(b) * h, w) {}
    float &operator()(int x, int y) { return v[size_t(y) * b + x]; }
    float an(int x, int y) const { return v[size_t(std::clamp(y, 0, h - 1)) * b + std::clamp(x, 0, b - 1)]; }
};

// Verschiebt und addiert ganze Zeilen, das rechnet der Prozessor in großen Stücken
static Raster weich(const Raster &r, float sigma)
{
    const int n = std::ceil(sigma * 2.6f);
    std::vector<float> k(2 * n + 1);
    float s = 0;
    for (int i = -n; i <= n; ++i) {
        s += k[i + n] = std::exp(-i * i / (2 * sigma * sigma));
    }
    Raster q(r.b, r.h), a(r.b, r.h);
    std::vector<float> lang(r.b + 2 * n);
    for (int y = 0; y < r.h; ++y) {
        const float *z = &r.v[size_t(y) * r.b];
        std::fill_n(lang.begin(), n, z[0]);
        std::copy_n(z, r.b, lang.begin() + n);
        std::fill_n(lang.begin() + n + r.b, n, z[r.b - 1]);
        float *ziel = &q(0, y);
        for (int i = 0; i <= 2 * n; ++i) {
            const float f = k[i] / s, *l = &lang[i];
            for (int x = 0; x < r.b; ++x) {
                ziel[x] += f * l[x];
            }
        }
    }
    for (int y = 0; y < r.h; ++y) {
        float *ziel = &a(0, y);
        for (int i = -n; i <= n; ++i) {
            const float f = k[i + n] / s, *z = &q(0, std::clamp(y + i, 0, r.h - 1));
            for (int x = 0; x < r.b; ++x) {
                ziel[x] += f * z[x];
            }
        }
    }
    return a;
}

// Abstand jedes Punktes zum nächsten in der Menge, zwei Durchläufe
static Raster abstand(const Raster &r, bool innen)
{
    struct V { int x, y; };
    std::vector<V> n(r.v.size());
    const auto weit = [](V a) { return a.x * a.x + a.y * a.y; };
    for (size_t i = 0; i < n.size(); ++i) {
        n[i] = (r.v[i] >= .5f) == innen ? V{0, 0} : V{4000, 4000};
    }
    const auto pruefe = [&](int x, int y, int dx, int dy) {
        if (x + dx < 0 || y + dy < 0 || x + dx >= r.b || y + dy >= r.h) {
            return;
        }
        V a = n[size_t(y + dy) * r.b + x + dx];
        a = {a.x + dx, a.y + dy};
        V &z = n[size_t(y) * r.b + x];
        if (weit(a) < weit(z)) {
            z = a;
        }
    };
    for (int y = 0; y < r.h; ++y) {
        for (int x = 0; x < r.b; ++x) {
            pruefe(x, y, -1, 0), pruefe(x, y, 0, -1), pruefe(x, y, -1, -1), pruefe(x, y, 1, -1);
        }
        for (int x = r.b; x--;) {
            pruefe(x, y, 1, 0);
        }
    }
    for (int y = r.h; y--;) {
        for (int x = r.b; x--;) {
            pruefe(x, y, 1, 0), pruefe(x, y, 0, 1), pruefe(x, y, 1, 1), pruefe(x, y, -1, 1);
        }
        for (int x = 0; x < r.b; ++x) {
            pruefe(x, y, -1, 0);
        }
    }
    Raster a(r.b, r.h);
    for (size_t i = 0; i < n.size(); ++i) {
        a.v[i] = std::sqrt(float(weit(n[i])));
    }
    return a;
}

// Die Form als Wassertropfen: Δu = -2, am Rand 0. Die Wurzel daraus ist die Höhe, bei einem Streifen genau ein Halbkreis.
// Anders als beim Abstand zum Rand entstehen dabei keine Grate. Erst grob gelöst, dann fein nachgezogen.
static Raster tropfen(const Raster &voll, int k)
{
    const auto loese = [](Raster &u, const Raster &m, float q, float w, int male) {
        std::vector<int> drin;
        for (int y = 1; y < m.h - 1; ++y) {
            for (int x = 1; x < m.b - 1; ++x) {
                if (m.v[size_t(y) * m.b + x] >= .5f) {
                    drin.push_back(y * m.b + x);
                }
            }
        }
        float *v = u.v.data();
        while (male--) {
            for (int i : drin) {
                v[i] += w * ((v[i - 1] + v[i + 1] + v[i - u.b] + v[i + u.b] + q) / 4 - v[i]);
            }
        }
    };
    Raster grob(voll.b / k, voll.h / k), g(grob.b, grob.h), u(voll.b, voll.h);
    for (int y = 0; y < grob.h; ++y) {
        for (int x = 0; x < grob.b; ++x) {
            grob(x, y) = voll.an(x * k + k / 2, y * k + k / 2);
        }
    }
    loese(g, grob, 2.f * k * k, 1.6f, 40);
    for (int y = 0; y < u.h; ++y) {
        for (int x = 0; x < u.b; ++x) {
            if (voll.an(x, y) >= .5f) {
                const float a = (x + .5f) / k - .5f, b = (y + .5f) / k - .5f;
                const int i = std::floor(a), j = std::floor(b);
                const float fx = a - i, fy = b - j;
                u(x, y) = (g.an(i, j) * (1 - fx) + g.an(i + 1, j) * fx) * (1 - fy) + (g.an(i, j + 1) * (1 - fx) + g.an(i + 1, j + 1) * fx) * fy;
            }
        }
    }
    loese(u, voll, 2, 1.3f, 14);
    return u;
}

static void hochladen(GLuint t, const Raster &r, const std::vector<float> &daten, GLenum innen, GLenum art)
{
    glBindTexture(GL_TEXTURE_2D, t);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
    glTexImage2D(GL_TEXTURE_2D, 0, innen, r.b, r.h, 0, art, GL_FLOAT, daten.empty() ? nullptr : daten.data());
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glBindTexture(GL_TEXTURE_2D, 0);
}

static constexpr int VOLL = -1; // ein gewöhnlicher Cursor

// Ein Cursor, wie ihn die Shader brauchen. Alles in Bildpunkten des Cursor-Bildes, samt Platz ringsum für den Schatten.
struct Form
{
    GLuint texturen[4] = {}; // form, bild, kraft, profil
    std::vector<float> profil = std::vector<float>(96 * 4); // mittlere Farbe je Abstand zum Rand, von -28 bis 4
    QPointF punkt;  // der Klickpunkt
    QSizeF gross;
    QVector4D fein{1, 1, 0, 0};
    QPointF mitte;  // Schwerpunkt, vom Klickpunkt aus
    float fuellung = 0, kante = 1; // Helligkeit
    float tiefste = 0; // Abstand der innersten Stelle zum Rand
    bool gemischt = false; // steht in einer leeren schon etwas?
    Form(const QImage &roh, const QPointF &klick, int rand, float mass, int stoff);
    Form(const Form &a, const Form &b); // leer, groß genug für beide
    ~Form() { glDeleteTextures(4, texturen); }
    Q_DISABLE_COPY_MOVE(Form)
    QRectF lage() const { return QRectF(-punkt, gross); }
};

static void binden(int platz, GLuint t)
{
    glActiveTexture(GL_TEXTURE0 + platz);
    glBindTexture(GL_TEXTURE_2D, t);
}

Form::Form(const Form &a, const Form &b)
{
    const QRectF l = a.lage() | b.lage();
    punkt = -l.topLeft();
    gross = l.size();
    glGenTextures(4, texturen);
    for (GLuint t : {texturen[0], texturen[1], texturen[2]}) {
        hochladen(t, Raster(std::ceil(gross.width() * 2), std::ceil(gross.height() * 2)), {}, GL_RGBA16F, GL_RGBA);
    }
}

// rand: Platz ringsum in Bildpunkten, mass: 1 bei einem Cursor der Größe 32
Form::Form(const QImage &roh, const QPointF &klick, int rand, float mass, int stoff)
    : punkt(klick + QPointF(rand, rand))
{
    const QImage bild = roh.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    const int k = bild.height() > 64 ? 2 : 3; // so viel feiner wird die Form gerechnet
    Raster klein(bild.width(), bild.height());
    Raster kasten(klein.b + 2 * rand, klein.h + 2 * rand), kraft(kasten.b, kasten.h);
    gross = QSizeF(kasten.b, kasten.h);
    fein = QVector4D(gross.width() / (klein.b + 2 * SAUM), gross.height() / (klein.h + 2 * SAUM), float(rand - SAUM) / (klein.b + 2 * SAUM), float(rand - SAUM) / (klein.h + 2 * SAUM));
    std::vector<float> farben(kasten.v.size() * 4);
    for (int y = 0; y < klein.h; ++y) {
        const auto *z = reinterpret_cast<const QRgb *>(bild.constScanLine(y));
        for (int x = 0; x < klein.b; ++x) {
            const int a = qAlpha(z[x]);
            if (a < 8) {
                continue; // leer oder die Marke
            }
            // Die Form beginnt schon bei wenig Deckkraft, sonst schrumpften durchscheinende Cursor.
            klein(x, y) = stoff == VOLL ? a / 255.f : std::min(1.f, a / (.6f * FUELLUNG));
            kasten(x + rand, y + rand) = a;
            float *f = &farben[(size_t(y + rand) * kasten.b + x + rand) * 4];
            f[0] = qRed(z[x]) / 255.f, f[1] = qGreen(z[x]) / 255.f, f[2] = qBlue(z[x]) / 255.f, f[3] = a / 255.f;
        }
    }
    // Verblassende Ladepunkte verblassen auch als Glas. Gezählt wird die deckendste Stelle ringsum, damit Kanten nicht blasser werden.
    for (int y = 0; y < kasten.h; ++y) {
        for (int x = 0; x < kasten.b; ++x) {
            float a = 0;
            for (int j = std::max(0, y - 3); j <= std::min(kasten.h - 1, y + 3); ++j) {
                for (int i = std::max(0, x - 3); i <= std::min(kasten.b - 1, x + 3); ++i) {
                    a = std::max(a, kasten(i, j));
                }
            }
            kraft(x, y) = std::clamp((a / FUELLUNG - .3f) / .45f, 0.f, 1.f);
        }
    }
    kraft = weich(kraft, 1);

    // Der Schatten liegt etwas tiefer und ist so weich, dass die grobe Auflösung reicht
    Raster dunkel(kasten.b, kasten.h);
    const int tiefer = std::lround(1.6f * mass);
    for (int y = 0; y < klein.h; ++y) {
        for (int x = 0; x < klein.b && y + rand + tiefer < kasten.h; ++x) {
            dunkel(x + rand, y + rand + tiefer) = klein(x, y);
        }
    }
    dunkel = weich(dunkel, 2.2f * mass);

    Raster voll((klein.b + 2 * SAUM) * k, (klein.h + 2 * SAUM) * k);
    for (int y = 0; y < voll.h; ++y) {
        const float v = (y + .5f) / k - SAUM - .5f;
        const int j = std::floor(v);
        const float fy = v - j;
        for (int x = 0; x < voll.b; ++x) {
            const float u = (x + .5f) / k - SAUM - .5f;
            const int i = std::floor(u);
            const auto p = [&](int i, int j) { return i < 0 || j < 0 || i >= klein.b || j >= klein.h ? 0.f : klein(i, j); };
            const float fx = u - i;
            voll(x, y) = (p(i, j) * (1 - fx) + p(i + 1, j) * fx) * (1 - fy) + (p(i, j + 1) * (1 - fx) + p(i + 1, j + 1) * fx) * fy;
        }
    }
    const Raster aussen = abstand(voll, true), innen = abstand(voll, false);
    Raster weg(voll.b, voll.h);
    for (size_t i = 0; i < weg.v.size(); ++i) {
        weg.v[i] = aussen.v[i] - innen.v[i] + (aussen.v[i] > 0 ? -.5f : .5f);
    }
    weg = weich(weg, .28f * k);
    const Raster hoch = tropfen(voll, k);
    Raster nx(voll.b, voll.h), ny(voll.b, voll.h);
    for (int y = 0; y < voll.h; ++y) {
        for (int x = 0; x < voll.b; ++x) {
            const float dx = (hoch.an(x + 1, y) - hoch.an(x - 1, y)) / 2, dy = (hoch.an(x, y + 1) - hoch.an(x, y - 1)) / 2;
            const float l = std::sqrt(4 * hoch.an(x, y) + dx * dx + dy * dy);
            if (l > 0) {
                nx(x, y) = dx / l, ny(x, y) = dy / l;
            }
        }
    }
    // Ohne das wäre die Neigung am Rand so treppig wie das Raster
    nx = weich(nx, .45f * mass * k), ny = weich(ny, .45f * mass * k);
    std::vector<float> daten(voll.v.size() * 4), zwei(kasten.v.size() * 2);
    for (size_t i = 0; i < voll.v.size(); ++i) {
        // Das Weichzeichnen mischt am Rand das leere Draußen hinein, das gleicht dieser Faktor aus
        const float f = 1 + std::clamp(1 + weg.v[i] / (.9f * mass * k), 0.f, 1.f);
        daten[4 * i] = weg.v[i] / k, daten[4 * i + 1] = nx.v[i] * f, daten[4 * i + 2] = ny.v[i] * f;
    }
    for (size_t i = 0; i < kasten.v.size(); ++i) {
        zwei[2 * i] = kraft.v[i], zwei[2 * i + 1] = dunkel.v[i];
    }
    // Schwerpunkt, und wie hell Füllung und Rand sind
    tiefste = -*std::min_element(weg.v.begin(), weg.v.end()) / k;
    double sx = 0, sy = 0, n = 0, h[2] = {}, hn[2] = {};
    for (int y = 0; y < klein.h; ++y) {
        for (int x = 0; x < klein.b; ++x) {
            if (klein(x, y) < .5f) {
                continue;
            }
            sx += x + .5, sy += y + .5, ++n;
            const float d = -weg((x + SAUM) * k + k / 2, (y + SAUM) * k + k / 2) / k;
            const float *f = &farben[(size_t(y + rand) * kasten.b + x + rand) * 4];
            const int wo = d > .55f * tiefste ? 0 : d < 1.2f ? 1 : 2;
            if (wo < 2 && f[3] > 0) {
                h[wo] += (.2126f * f[0] + .7152f * f[1] + .0722f * f[2]) / f[3], ++hn[wo];
            }
        }
    }
    mitte = n ? QPointF(sx / n, sy / n) - klick : QPointF();
    fuellung = hn[0] ? h[0] / hn[0] : 0;
    kante = hn[1] ? h[1] / hn[1] : fuellung;
    std::vector<float> zahl(96);
    for (int y = 0; y < voll.h; ++y) {
        for (int x = 0; x < voll.b; ++x) {
            const int i = std::clamp(int((weg(x, y) / k + 28) * 3), 0, 95);
            const float u = (x + .5f) / k - SAUM + rand - .5f, v = (y + .5f) / k - SAUM + rand - .5f;
            const int a = u, b = v;
            const float fx = u - a, fy = v - b, g[4] = {(1 - fx) * (1 - fy), fx * (1 - fy), (1 - fx) * fy, fx * fy};
            for (int q = 0; q < 4; ++q) {
                const float *f = &farben[(size_t(b + q / 2) * kasten.b + a + q % 2) * 4];
                for (int c = 0; c < 4; ++c) {
                    profil[4 * i + c] += g[q] * f[c];
                }
            }
            ++zahl[i];
        }
    }
    // Lücken bekommen die nächste Farbe weiter außen, ganz außen ist nichts
    for (int i = 95; i >= 0; --i) {
        for (int c = 0; c < 4; ++c) {
            profil[4 * i + c] = zahl[i] ? profil[4 * i + c] / zahl[i] : i < 95 ? profil[4 * i + 4 + c] : 0;
        }
    }
    glGenTextures(4, texturen);
    hochladen(texturen[3], Raster(96, 1), profil, GL_RGBA16F, GL_RGBA);
    hochladen(texturen[0], voll, daten, GL_RGBA16F, GL_RGBA);
    hochladen(texturen[1], kasten, farben, GL_RGBA16F, GL_RGBA);
    hochladen(texturen[2], kraft, zwei, GL_RG16F, GL_RG);
}

// ---------------------------------------------------------------- Zusatz

// Webseiten und Spiele bringen eigene Cursor mit. Wo der Klickpunkt sitzt, verrät, was es ist: oben links ein Pfeil, oben in der
// Mitte eine Hand. Alles andere, etwa Fadenkreuz oder Pinsel, hat seinen Sinn und bleibt.
// shortcut: ein Pfeil mit Zusatzzeichen verliert das Zeichen, erst nötig, wenn das in einem Programm stört
static QByteArray fremder(const QImage &roh, const QPointF &klick)
{
    if (roh.width() > 256 || roh.height() > 256) {
        return {};
    }
    const QImage bild = roh.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QRect da;
    for (int y = 0; y < bild.height(); ++y) {
        const auto *z = reinterpret_cast<const QRgb *>(bild.constScanLine(y));
        for (int x = 0; x < bild.width(); ++x) {
            if (qAlpha(z[x]) > 100) {
                da |= QRect(x, y, 1, 1);
            }
        }
    }
    if (da.width() < 8 || da.height() < 8) {
        return {}; // versteckt oder nur ein Punkt
    }
    const double x = (klick.x() - da.x()) / da.width(), y = (klick.y() - da.y()) / da.height();
    return y > .2 || y < -.3 || x < -.3 || x > .6 ? QByteArray() : x < .2 ? QByteArrayLiteral("default") : QByteArrayLiteral("pointer");
}

// Alle Bilder einer Form, auch wenn sie im Design unter einem älteren Namen steht
static QList<CursorSprite> bilder_von(const CursorTheme &thema, const QByteArray &gestalt)
{
    auto bilder = thema.shape(gestalt);
    for (const QByteArray &n : bilder.isEmpty() ? CursorShape::alternatives(gestalt) : QList<QByteArray>()) {
        if (bilder = thema.shape(n); !bilder.isEmpty()) {
            break;
        }
    }
    return bilder;
}

class GlasEffect : public Effect
{
    Q_OBJECT

public:
    GlasEffect();
    ~GlasEffect() override;

    void prePaintScreen(ScreenPrePaintData &data) override;
    bool paintScreen(const RenderTarget &renderTarget, const RenderViewport &viewport, int mask, const Region &deviceRegion, LogicalOutput *screen) override;
    void postPaintScreen() override;
    bool isActive() const override { return m_selbst && !Cursors::self()->isCursorHidden(); }
    // Ein Vollbild-Programm am Cursor vorbei anzuzeigen ließe das Glas verschwinden. Spiele ohne Cursor trifft es nicht.
    bool blocksDirectScanout() const override { return isActive(); }
    int requestedEffectChainPosition() const override { return 99; }

private:
    using Uhr = std::chrono::steady_clock;
    static constexpr double DAUER = 190; // ms je Übergang
    void reglerLesen();
    void neuesBild();
    void bewegt();
    void uebernehmen();
    std::shared_ptr<Form> form(const QImage &bild, const QPointF &klick);
    void mische();
    void male(const RenderTarget &renderTarget, const RenderViewport &viewport);
    void messe(const QSizeF &flaeche, const QPointF &punkt, double mass);
    bool fliesst() const { return m_von != nullptr; }

    std::unique_ptr<GLShader> m_shader, m_mischer, m_messer;
    QHash<qint64, std::shared_ptr<Form>> m_formen;
    std::unique_ptr<GLTexture> m_grund;
    std::unique_ptr<GLFramebuffer> m_grundZiel;
    QFileSystemWatcher m_waechter;
    QString m_datei;
    QVector4D m_regler[2] = {{.06f, .5f, .5f, .1f}, {.3f, .45f, .35f, .5f}}; // wie REGLER in src/kern.rs
    bool m_auto = false; // hell auf Dunklem, dunkel auf Hellem

    bool m_selbst = false; // malt dieser Zusatz gerade oder KWin?
    bool m_ersatz = false; // ein Programm zeigt einen eigenen Pfeil oder eine eigene Hand
    CursorTheme m_thema;
    int m_stoff = VOLL;
    std::shared_ptr<Form> m_ziel, m_von, m_jetzt; // m_jetzt: die Mischung unterwegs
    QByteArray m_gestalt;  // welcher Cursor aus dem Design, leer bei Programmen mit eigenem
    double m_punkte = 1;   // so groß ist ein Bildpunkt des Cursors auf dem Bildschirm
    float m_mass = 1;
    double m_wie_weit = 1; // 0 bis 1 im Übergang, schon mit Kurve
    Uhr::time_point m_beginn, m_zuletzt, m_passt_bis;
    QPointF m_ort, m_weg, m_tempo; // Punkte und Punkte je ms
    double m_druck = 1;
    bool m_gedrueckt = false, m_bestellt = false, m_erste_messung = true;
    GLuint m_hellig[2] = {}, m_leinwand = 0;
    double m_ms = 0; // seit dem letzten Bild
    Rect m_kasten;
    bool m_zeigen = false;
};

GlasEffect::GlasEffect()
{
    effects->makeOpenGLContextCurrent();
    auto *s = ShaderManager::instance();
    m_shader = s->generateCustomShader(ShaderTrait::MapTexture, s_ecken, s_glas);
    m_mischer = s->generateCustomShader(ShaderTrait::MapTexture, s_ganz, s_mischen);
    m_messer = s->generateCustomShader(ShaderTrait::MapTexture, s_ganz, s_messen);
    if (!m_shader || !m_mischer || !m_messer) {
        qWarning("zeigerglas: Shader lässt sich nicht laden, der Cursor bleibt ein gewöhnliches Bild");
        return;
    }
    glGenFramebuffers(1, &m_leinwand);
    glGenTextures(2, m_hellig);
    for (GLuint t : m_hellig) {
        hochladen(t, Raster(1, 1), {}, GL_RGBA16F, GL_RGBA);
    }
    m_ort = Cursors::self()->mouse()->pos();
    connect(Cursors::self(), &Cursors::currentCursorChanged, this, &GlasEffect::neuesBild);
    connect(Cursors::self(), &Cursors::positionChanged, this, &GlasEffect::bewegt);
    connect(Cursors::self(), &Cursors::hiddenChanged, this, &GlasEffect::bewegt);
    connect(Cursors::self()->mouse(), &Cursor::themeChanged, this, [this] {
        effects->makeOpenGLContextCurrent();
        m_formen.clear();
    });
    connect(effects, &EffectsHandler::mouseChanged, this, [this](const QPointF &, const QPointF &, Qt::MouseButtons jetzt) {
        if (m_gedrueckt != (jetzt != Qt::NoButton)) {
            m_gedrueckt = !m_gedrueckt;
            if (isActive()) {
                effects->addRepaint(m_kasten);
            }
        }
    });
    const QString ordner = QStandardPaths::writableLocation(QStandardPaths::ConfigLocation);
    m_datei = ordner + QStringLiteral("/zeiger-glas");
    m_waechter.addPaths({ordner, m_datei}); // der Ordner, weil es die Datei beim ersten Mal noch nicht gibt
    connect(&m_waechter, &QFileSystemWatcher::fileChanged, this, &GlasEffect::reglerLesen);
    connect(&m_waechter, &QFileSystemWatcher::directoryChanged, this, [this] {
        if (m_waechter.files().isEmpty() && QFile::exists(m_datei)) {
            m_waechter.addPath(m_datei);
            reglerLesen();
        }
    });
    reglerLesen();
    neuesBild();
}

void GlasEffect::reglerLesen()
{
    QFile f(m_datei);
    if (!f.open(QIODevice::ReadOnly)) {
        return;
    }
    const auto teile = f.read(200).simplified().split(' ');
    float z[9] = {};
    if (teile.size() != 8 && teile.size() != 9) { // die neunte Zahl kam später dazu
        return;
    }
    for (int i = 0; i < teile.size(); ++i) {
        bool gut;
        z[i] = teile[i].toFloat(&gut);
        if (!gut || !(z[i] >= 0 && z[i] <= 1)) {
            return; // halb geschrieben, gleich kommt der Rest
        }
    }
    m_regler[0] = {z[0], z[1], z[2], z[3]};
    m_regler[1] = {z[4], z[5], z[6], z[7]};
    if (m_auto != (z[8] > .5f)) {
        m_auto = !m_auto;
        m_erste_messung = true;
        uebernehmen();
    }
    effects->addRepaint(m_kasten);
}

GlasEffect::~GlasEffect()
{
    effects->makeOpenGLContextCurrent();
    m_formen.clear();
    m_ziel = m_von = m_jetzt = nullptr;
    glDeleteTextures(2, m_hellig);
    glDeleteFramebuffers(1, &m_leinwand);
    if (effects->scene()) {
        effects->scene()->cursorItem()->setOpacity(1);
    }
    effects->addRepaint(m_kasten);
}

std::shared_ptr<Form> GlasEffect::form(const QImage &bild, const QPointF &klick)
{
    auto &f = m_formen[bild.cacheKey()];
    if (!f) {
        if (m_formen.size() > 250) { // je rund 140 KB
            m_formen.clear();
            return form(bild, klick);
        }
        effects->makeOpenGLContextCurrent();
        f = std::make_shared<Form>(bild, klick, std::ceil(12 * m_mass), m_mass, m_stoff);
    }
    return f;
}

void GlasEffect::neuesBild()
{
    QImage bild;
    QPointF klick;
    QByteArray gestalt;
    bool ersatz = false;
    const Cursor *cursor = Cursors::self()->currentCursor();
    const CursorSource *quelle = cursor ? cursor->source() : nullptr;
    if (auto s = qobject_cast<const ShapeCursorSource *>(quelle)) {
        bild = s->image();
        klick = s->hotspot();
        gestalt = s->shape();
        m_thema = s->theme();
        const auto bilder = bilder_von(m_thema, gestalt);
        // Steht das letzte Bild ewig, sind die davor nur der eingebaute Übergang vom Pfeil. Den macht der Zusatz besser.
        if (bilder.size() > 1 && bilder.last().delay() > std::chrono::hours(1)) {
            bild = bilder.last().data();
            klick = bilder.last().hotspot();
        }
    } else if (auto s = qobject_cast<const SurfaceCursorSource *>(quelle); s && s->surface() && s->surface()->buffer()) {
        // Programme, die ihren Cursor selbst laden, zeigen dieselben Dateien, samt eingebautem Übergang vom Pfeil.
        // shortcut: dort fließt es weiter nur vom Pfeil aus, erst nötig, wenn ein oft benutztes Programm das so macht
        const GraphicsBufferView sicht(s->surface()->buffer());
        if (const QImage *b = sicht.image(); !sicht.isNull() && b && stoff(*b) != VOLL) {
            bild = b->copy();
            klick = s->hotspot();
        } else if (!sicht.isNull() && b && s->size().width() > 0) {
            if (gestalt = fremder(*b, s->hotspot() * (b->width() / s->size().width())); !gestalt.isEmpty()) {
                const Cursor *maus = Cursors::self()->mouse();
                if (m_thema.name() != maus->themeName() || m_thema.size() != maus->themeSize()) {
                    m_thema = CursorTheme(maus->themeName(), maus->themeSize(), m_thema.isEmpty() ? 1 : m_thema.devicePixelRatio());
                }
                if (const auto bilder = bilder_von(m_thema, gestalt); !bilder.isEmpty()) {
                    bild = bilder.last().data();
                    klick = bilder.last().hotspot();
                    ersatz = true;
                }
            }
        }
    }
    m_ersatz = ersatz;
    const int stoff_neu = stoff(bild);
    if (bild.isNull() || bild.width() > 512 || bild.height() > 512) {
        m_ziel = m_von = m_jetzt = nullptr;
        m_gestalt.clear();
        uebernehmen();
        return;
    }
    const double dichte = gestalt.isEmpty() ? bild.width() / quelle->size().width() : bild.devicePixelRatio();
    const float mass = std::max(1, cursor->themeSize()) * dichte / 32;
    const bool passt = m_ziel && stoff_neu == m_stoff && mass == m_mass && !gestalt.isEmpty() && !m_gestalt.isEmpty() && !Cursors::self()->isCursorHidden();
    m_stoff = stoff_neu;
    m_mass = mass;
    m_punkte = 1 / dichte;
    const auto neu = form(bild, klick * dichte);
    if (neu != m_ziel) {
        if (!passt) {
            m_von = m_jetzt = nullptr;
        } else if (gestalt != m_gestalt) {
            // Mitten im Fließen geht es von dort weiter, wo der Umriss gerade ist
            effects->makeOpenGLContextCurrent();
            if (fliesst() && m_jetzt) {
                // Zwei Wechsel zwischen zwei Bildern: Dann ist die Mischung noch leer, und es bleibt beim bisherigen Anfang
                if (m_jetzt->gemischt) {
                    m_von = m_jetzt;
                }
                hochladen(m_von->texturen[3], Raster(96, 1), m_von->profil, GL_RGBA16F, GL_RGBA);
            } else {
                m_von = m_ziel;
            }
            m_jetzt = std::make_shared<Form>(*m_von, *neu);
            m_beginn = Uhr::now();
            m_wie_weit = 0;
        } else if (fliesst() && !m_jetzt->lage().contains(neu->lage())) {
            // Ein Lade-Cursor läuft schon, während er noch entsteht
            effects->makeOpenGLContextCurrent();
            m_jetzt = std::make_shared<Form>(*m_von, *neu);
        }
        m_ziel = neu;
    }
    m_gestalt = gestalt;
    uebernehmen();
}

// Gewöhnliche Cursor malt KWin selbst, das ist schneller. Nur unterwegs, mit angepasster Farbe oder statt eines fremden Cursors übernimmt der Zusatz.
void GlasEffect::uebernehmen()
{
    m_selbst = m_ziel && (m_stoff != VOLL || m_auto || m_ersatz || fliesst());
    // Nur unsichtbar statt versteckt: So merkt man weiterhin, ob ein anderer den Cursor versteckt.
    effects->scene()->cursorItem()->setOpacity(m_selbst ? 0 : 1);
    bewegt();
}

void GlasEffect::bewegt()
{
    const QPointF ort = Cursors::self()->mouse()->pos();
    m_weg += ort - m_ort;
    m_ort = ort;
    m_passt_bis = Uhr::now() + std::chrono::milliseconds(500);
    Rect neu;
    if (isActive()) {
        QRectF l = m_ziel->lage();
        if (fliesst()) {
            l |= m_von->lage();
        }
        const double f = m_punkte * (m_stoff == VOLL ? 1 : 1.2); // Platz zum Dehnen
        neu = RectF(ort + l.topLeft() * f, l.size() * f).roundedOut();
    }
    if (neu != m_kasten) {
        effects->addRepaint(m_kasten);
    }
    m_kasten = neu;
    effects->addRepaint(m_kasten);
}

void GlasEffect::prePaintScreen(ScreenPrePaintData &data)
{
    // Ohne frame ist es ein Bildschirmfoto: Dort gehört der Cursor nur hinein, wenn er bestellt wurde.
    m_zeigen = data.frame || (data.view && data.view->shouldRenderItem(effects->scene()->cursorItem()));
    if (isActive() && data.screen && RectF(data.screen->geometryF()).intersects(RectF(m_kasten))) {
        // Immer den ganzen Kasten, sonst bräche das Glas sein eigenes altes Bild. Was darunter neu ist, verrät KWin hier noch nicht.
        data.paint += m_kasten;
    }
    if (isActive() && data.frame) {
        const auto jetzt = Uhr::now();
        // Nach einer Pause zählt ein Bild nicht als lang, sonst springt alles
        m_ms = std::clamp(std::chrono::duration<double, std::milli>(jetzt - m_zuletzt).count(), .1, 20.);
        m_zuletzt = jetzt;
        if (!m_bestellt) { // ein Programm hat etwas Neues gezeigt, vielleicht unter dem Cursor
            m_passt_bis = std::max(m_passt_bis, jetzt + std::chrono::milliseconds(500));
        }
        m_bestellt = false;
        m_tempo += (m_weg / m_ms - m_tempo) * (1 - std::exp(-m_ms / 45));
        m_weg = QPointF();
        m_druck += ((m_gedrueckt ? .88 : 1) - m_druck) * (1 - std::exp(-m_ms / (m_gedrueckt ? 35 : 75)));
        if (fliesst()) {
            const double u = std::clamp(std::chrono::duration<double, std::milli>(jetzt - m_beginn).count() / DAUER, 0., 1.);
            m_wie_weit = 1 - std::pow(1 - u, 2.4) * (1 + 1.4 * u); // schnell los, weich an
            if (u >= 1) {
                m_von = m_jetzt = nullptr;
            }
        }
    }
    effects->prePaintScreen(data);
}

bool GlasEffect::paintScreen(const RenderTarget &renderTarget, const RenderViewport &viewport, int mask, const Region &deviceRegion, LogicalOutput *screen)
{
    if (!effects->paintScreen(renderTarget, viewport, mask, deviceRegion, screen)) {
        return false;
    }
    if (m_zeigen && isActive() && viewport.renderRect().intersects(RectF(m_kasten)) && deviceRegion.intersects(viewport.mapToDeviceCoordinatesAligned(m_kasten))) {
        male(renderTarget, viewport);
    }
    return true;
}

void GlasEffect::postPaintScreen()
{
    effects->postPaintScreen();
    if (m_selbst && m_stoff == VOLL && !m_auto && !m_ersatz && !fliesst()) {
        uebernehmen(); // angekommen, ab hier malt wieder KWin
        return;
    }
    const bool lebt = m_stoff != VOLL && (std::hypot(m_tempo.x(), m_tempo.y()) > .02 || std::abs(m_druck - (m_gedrueckt ? .88 : 1)) > .002);
    if (isActive() && (fliesst() || lebt || (m_auto && Uhr::now() < m_passt_bis))) {
        m_bestellt = true;
        effects->addRepaint(m_kasten);
    }
}

// Ein Viereck über das ganze Ziel, Ecken von 0 bis 1
static bool viereck()
{
    GLVertexBuffer *vbo = GLVertexBuffer::streamingBuffer();
    vbo->reset();
    vbo->setAttribLayout(std::span(GLVertexBuffer::GLVertex2DLayout), sizeof(GLVertex2D));
    auto karte = vbo->map<GLVertex2D>(6);
    if (!karte) {
        return false;
    }
    constexpr float e[6][2] = {{0, 0}, {1, 1}, {0, 1}, {0, 0}, {1, 0}, {1, 1}};
    for (int i = 0; i < 6; ++i) {
        (*karte)[i] = GLVertex2D{.position = QVector2D(e[i][0], e[i][1]), .texcoord = QVector2D(e[i][0], e[i][1])};
    }
    vbo->unmap();
    vbo->bindArrays();
    vbo->draw(GL_TRIANGLES, 0, 6);
    vbo->unbindArrays();
    return true;
}

static QVector4D vier(const QPointF &a, const QSizeF &b)
{
    return QVector4D(a.x(), a.y(), b.width(), b.height());
}

void GlasEffect::mische()
{
    const Form &a = *m_von, &b = *m_ziel;
    Form &z = *m_jetzt;
    const float e = m_wie_weit;
    z.gemischt = true;
    z.mitte = a.mitte * (1 - e) + b.mitte * e;
    z.fuellung = a.fuellung * (1 - e) + b.fuellung * e;
    z.kante = a.kante * (1 - e) + b.kante * e;
    z.tiefste = a.tiefste * (1 - e) + b.tiefste * e;
    for (size_t i = 0; i < z.profil.size(); ++i) {
        z.profil[i] = a.profil[i] * (1 - e) + b.profil[i] * e;
    }
    GLFramebuffer leinwand(m_leinwand, QSize(std::ceil(z.gross.width() * 2), std::ceil(z.gross.height() * 2)));
    GLFramebuffer::pushFramebuffer(&leinwand);
    glDisable(GL_BLEND);
    ShaderBinder binder(m_mischer.get());
    const char *namen[8] = {"formA", "bildA", "kraftA", "profilA", "formB", "bildB", "kraftB", "profilB"};
    for (int i = 0; i < 8; ++i) {
        binden(i, (i < 4 ? a : b).texturen[i % 4]);
        m_mischer->setUniform(namen[i], i);
    }
    m_mischer->setUniform("lageA", vier(a.punkt, a.gross));
    m_mischer->setUniform("lageB", vier(b.punkt, b.gross));
    m_mischer->setUniform("feinA", a.fein);
    m_mischer->setUniform("feinB", b.fein);
    m_mischer->setUniform("mitteA", QVector2D(a.mitte));
    m_mischer->setUniform("mitteB", QVector2D(b.mitte));
    m_mischer->setUniform("feld", vier(-z.punkt, z.gross));
    m_mischer->setUniform("e", e);
    m_mischer->setUniform("mass", m_mass);
    m_mischer->setUniform("tief", std::min(a.tiefste, b.tiefste));
    for (int i = 0; i < 3; ++i) {
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, z.texturen[i], 0);
        m_mischer->setUniform("was", i);
        viereck();
    }
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, 0, 0);
    for (int i = 8; i--;) {
        binden(i, 0);
    }
    GLFramebuffer::popFramebuffer();
}

void GlasEffect::messe(const QSizeF &flaeche, const QPointF &punkt, double mass)
{
    GLFramebuffer leinwand(m_leinwand, QSize(1, 1));
    GLFramebuffer::pushFramebuffer(&leinwand);
    glDisable(GL_BLEND);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, m_hellig[1], 0);
    ShaderBinder binder(m_messer.get());
    const QPointF m = punkt + m_ziel->mitte * mass;
    const double weit = 30 * m_mass * mass;
    m_messer->setUniform("stelle", QVector4D(m.x() / flaeche.width(), m.y() / flaeche.height(), weit / flaeche.width(), weit / flaeche.height()));
    m_messer->setUniform("neu", m_erste_messung ? 2.f : float(1 - std::exp(-m_ms / 80)));
    m_messer->setUniform("grund", 0);
    m_messer->setUniform("vorher", 1);
    binden(1, m_hellig[0]);
    binden(0, m_grund->texture());
    viereck();
    m_erste_messung = false;
    binden(1, 0);
    binden(0, 0);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, 0, 0);
    GLFramebuffer::popFramebuffer();
    std::swap(m_hellig[0], m_hellig[1]);
}

void GlasEffect::male(const RenderTarget &renderTarget, const RenderViewport &viewport)
{
    const double s = viewport.scale();
    const QSize gross(std::ceil(m_kasten.width() * s), std::ceil(m_kasten.height() * s));
    const GLenum art = renderTarget.texture() ? renderTarget.texture()->internalFormat() : GL_RGBA8;
    const double mass = m_punkte * s;
    const QPointF punkt = (m_ort - QPointF(m_kasten.topLeft())) * s;
    if (m_stoff != VOLL || m_auto) {
        if (!m_grund || m_grund->size() != gross || m_grund->internalFormat() != art) {
            m_grundZiel.reset();
            m_grund = GLTexture::allocate(art, gross);
            if (!m_grund) {
                return;
            }
            m_grund->setFilter(GL_LINEAR);
            m_grund->setWrapMode(GL_CLAMP_TO_EDGE);
            m_grund->bind(); // erst hier gelten die beiden
            m_grund->unbind();
            m_grundZiel = std::make_unique<GLFramebuffer>(m_grund.get());
        }
        if (!m_grundZiel->valid()) {
            return;
        }
        // Am Bildschirmrand steht nur ein Teil des Kastens zur Verfügung
        const Rect da = m_kasten & viewport.renderRect().roundedOut();
        const Rect ziel = RectF(da.translated(-m_kasten.topLeft())).scaled(s).rounded();
        if (!m_grundZiel->blitFromRenderTarget(renderTarget, viewport, da, ziel)) {
            return;
        }
        if (m_auto) {
            messe(gross, punkt, mass);
        }
    }
    if (fliesst()) {
        mische();
    }
    const Form &f = fliesst() ? *m_jetzt : *m_ziel;

    // In Fahrtrichtung länger, quer dazu schmaler, beim Klicken kleiner. Der Klickpunkt bleibt genau stehen.
    QVector4D zurueck(1 / mass, 0, 0, 1 / mass);
    if (m_stoff != VOLL) {
        const double v = std::hypot(m_tempo.x(), m_tempo.y());
        const double u = std::clamp((v - .5) / 4.5, 0., 1.), lang = 1 + .2 * u * (2 - u);
        const double x = v > 0 ? m_tempo.x() / v : 1, y = v > 0 ? m_tempo.y() / v : 0;
        const double a = 1 / (lang * m_druck * mass), b = std::sqrt(lang) / (m_druck * mass);
        zurueck = QVector4D(a * x * x + b * y * y, (a - b) * x * y, (a - b) * x * y, a * y * y + b * x * x);
    }
    QMatrix4x4 m = viewport.projectionMatrix();
    m.translate(m_kasten.x() * s, m_kasten.y() * s);
    ShaderBinder binder(m_shader.get());
    m_shader->setUniform("mvp", m);
    m_shader->setUniform("flaeche", QVector2D(gross.width(), gross.height()));
    m_shader->setUniform("punkt", QVector2D(punkt));
    m_shader->setUniform("dehnung", zurueck);
    m_shader->setUniform("lage", vier(f.punkt, f.gross));
    m_shader->setUniform("fein", f.fein);
    m_shader->setUniform("regler", m_regler[std::max(m_stoff, 0)]);
    m_shader->setUniform("blur", float(m_stoff));
    m_shader->setUniform("mass", float(m_mass * mass));
    m_shader->setUniform("auto_", QVector3D(m_auto, f.fuellung, f.kante));
    const char *namen[5] = {"grund", "form", "bild", "kraft", "hellig"};
    const GLuint t[5] = {m_grund ? m_grund->texture() : 0, f.texturen[0], f.texturen[1], f.texturen[2], m_hellig[0]};
    for (int i = 5; i--;) {
        m_shader->setUniform(namen[i], i);
        binden(i, t[i]);
    }
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    viereck();
    glDisable(GL_BLEND);
    for (int i = 5; i--;) {
        binden(i, 0);
    }
}

KWIN_EFFECT_FACTORY_SUPPORTED(GlasEffect, "metadata.json", return effects->isOpenGLCompositing();)

} // namespace KWin

#include "glas.moc"
