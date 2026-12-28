//! Небо, туман, прожекторы, трава и дальние деревья: то, для чего у окна свои шейдеры, а не шейдеры игры.
//!
//! Устройство неба взято из моделей игры: в куполе красный цвет вершины — доля горизонта, зелёный — нижнего цвета,
//! синий — верхнего; слой облаков погоды с номером N — это N-я форма `clouds.nif`. Туман шейдер поверхностей игры
//! сам не рисует, поэтому он накладывается отдельным проходом по глубине.
use crate::camera::Camera;
use crate::lighting::Fog;
use fk_core::sky::Fall;

type Rgb = [f32; 3];

/// Цвета неба на этот час.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tones {
    pub upper: Rgb,
    pub lower: Rgb,
    pub horizon: Rgb,
    pub sun: Rgb,
    pub stars: Rgb,
    pub to_sun: Rgb,
    pub day: bool,
    /// Луны: направление и насколько видны.
    pub moons: [(Rgb, f32); 2],
    /// Слои облаков: номер, цвет, непрозрачность и сдвиг текстуры.
    pub clouds: Vec<(usize, Rgb, f32, [f32; 2])>,
}
/// Осадки вокруг камеры.
#[derive(Clone, Debug, PartialEq)]
pub struct Shower {
    pub fall: Fall,
    pub wind: [f32; 2],
    /// На что умножается цвет текстуры.
    pub tint: Rgb,
    /// Что останавливает осадки сверху.
    pub roof: Option<std::sync::Arc<Roof>>,
}
/// Карта крыш: высота верхней поверхности над каждым квадратом. Так же делает игра: шейдер частиц (группа 3, варианты 4 и 5)
/// сравнивает место капли со снимком глубины сверху и отбрасывает то, что под крышей.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roof {
    /// Номер первого квадрата и число квадратов по стороне.
    pub from: [i32; 2],
    pub side: i32,
    pub tops: Vec<f32>,
}
impl Roof {
    /// Сторона квадрата.
    pub const STEP: f32 = 32.0;
    pub fn square(p: &Rgb) -> [i32; 2] {
        [p[0], p[1]].map(|x| (x / Roof::STEP).floor() as i32)
    }
    /// Скрыто ли это место крышей.
    pub fn covers(&self, p: &Rgb) -> bool {
        let [x, y] = Roof::square(p);
        let (x, y) = (x - self.from[0], y - self.from[1]);
        (0..self.side).contains(&x) && (0..self.side).contains(&y) && self.tops.get((y * self.side + x) as usize).is_some_and(|z| p[2] < *z)
    }
}
/// Одна частица: середина, полуоси и кусочек текстуры, плюс непрозрачность.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub at: Rgb,
    pub x: Rgb,
    pub y: Rgb,
    pub tile: u32,
    pub alpha: f32,
}
/// Насколько ветер сносит частицы: доля скорости падения при самом сильном. Подобрано на глаз.
const SWEEP: f32 = 0.6;
/// За какое время капля оставляет след. **[П]** Шейдер игры тянет её вдоль скорости, но сколько — решает движок; взят один кадр.
const TRAIL: f32 = 1.0 / 60.0;
/// Наименьшая полуширина капли на единицу расстояния. В текстуре игры сама струйка занимает одну точку из восьми: по числам записи
/// дальше двух шагов её не было бы видно вовсе.
const THIN: f32 = 0.005;
impl Shower {
    /// Сколько частиц летит разом. Предположение: игра хранит только «густоту» от 1 до 100.
    pub fn count(&self) -> usize {
        (self.fall.dense.max(0.2).sqrt() * 8000.0).clamp(2000.0, 24_000.0) as usize
    }
    /// Частицы в этот миг. Они стоят в мире, а не едут за камерой: куб вокруг неё лишь повторяется.
    pub fn drops(&self, cam: &Camera, time: f32) -> Vec<Drop> {
        let f = &self.fall;
        let (eye, area) = (cam.eye(), f.area.max(1.0));
        let (right, up, _) = cam.axes();
        let r = |i: usize, k: u32| {
            let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
            for (s, m) in [(15, 0x2C1B_3C6Du32), (12, 0x297A_2D39)] { x ^= x >> s; x = x.wrapping_mul(m) }
            (x ^ x >> 15) as f32 / u32::MAX as f32
        };
        // У неподвижного тумана скорости нет, но ветер его всё равно несёт.
        let push = SWEEP * f.speed.abs().max(60.0);
        let go = [self.wind[0] * push, self.wind[1] * push, -f.speed];
        let long = go.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-3);
        let way = go.map(|x| x / long);
        (0..self.count()).filter_map(|i| {
            let sway = if f.snow { let t = time * (0.5 + r(i, 5)) + r(i, 6) * 6.3; [t.sin() * 6.0, t.cos() * 6.0, 0.0] } else { [0.0; 3] };
            let at: Rgb = std::array::from_fn(|k| {
                let home = r(i, k as u32 + 1) * area + (go[k] as f64 * time as f64).rem_euclid(area as f64) as f32 + sway[k];
                eye[k] - area / 2.0 + (home - (eye[k] - area / 2.0)).rem_euclid(area)
            });
            let d: Rgb = std::array::from_fn(|k| at[k] - eye[k]);
            let far = d.iter().map(|x| x * x).sum::<f32>().sqrt();
            // Вплотную к глазу частица закрыла бы кадр, а у стенки куба пропадала бы рывком.
            let alpha = ((far - 12.0) / 40.0).clamp(0.0, 1.0) * ((area / 2.0 - far) / (area * 0.15)).clamp(0.0, 1.0);
            if alpha <= 0.0 || self.roof.as_ref().is_some_and(|r| r.covers(&at)) { return None }
            let (x, y) = if f.snow {
                let (s, c) = ((r(i, 4) * f.turn + f.spin * time * if r(i, 7) < 0.5 { 1.0 } else { -1.0 }).to_radians()).sin_cos();
                (std::array::from_fn(|k| (right[k] * c + up[k] * s) * f.size[0]), std::array::from_fn(|k| (up[k] * c - right[k] * s) * f.size[1]))
            } else {
                // Капля вытянута вдоль полёта и повёрнута к глазу ребром поперёк.
                let side = [way[1] * d[2] - way[2] * d[1], way[2] * d[0] - way[0] * d[2], way[0] * d[1] - way[1] * d[0]];
                let l = side.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-3);
                // Как в шейдере игры: след, умноженный на вторую сторону, и ещё сама эта сторона.
                let half = f.size[1] * (long * TRAIL / 2.0 + 1.0);
                (side.map(|x| x / l * f.size[0].max(far * THIN)), way.map(|x| -x * half))
            };
            Some(Drop { at, x, y, tile: (r(i, 8) * (f.tiles[0] * f.tiles[1]) as f32) as u32, alpha })
        }).collect()
    }
}
/// Цветокоррекция: насыщенность, яркость, контраст; доля и цвет тонировки. Середина контраста — серый 0,5
/// (предположение: в игре на её месте средняя яркость кадра).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub look: [f32; 3],
    pub tint: [f32; 4],
}
/// Прожектор: светит вдоль своей оси X.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub pos: Rgb,
    pub dir: Rgb,
    pub radius: f32,
    /// Полный угол в градусах.
    pub fov: f32,
    pub color: Rgb,
}
impl Beam {
    /// Яркость в точке: по расстоянию — как у обычных ламп игры, по углу — с мягким краем.
    pub fn at(&self, p: Rgb) -> f32 {
        let v: Rgb = std::array::from_fn(|i| p[i] - self.pos[i]);
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-4);
        let far = (1.0 - (l / self.radius.max(1.0)).powi(2)).max(0.0);
        let (outer, inner) = self.cone();
        let c = (0..3).map(|i| v[i] / l * self.dir[i]).sum::<f32>();
        far * ((c - outer) / (inner - outer)).clamp(0.0, 1.0)
    }
    /// Косинусы края и начала спада.
    pub fn cone(&self) -> (f32, f32) {
        let half = (self.fov.clamp(1.0, 179.0) / 2.0).to_radians();
        (half.cos(), (half * 0.8).cos())
    }
}
/// Во что превратился бы цвет точки в тумане.
pub fn fogged(c: Rgb, f: &Fog, far: f32) -> Rgb {
    let k = f.at(far);
    std::array::from_fn(|i| { let t = f.near[i] + (f.far[i] - f.near[i]) * k; c[i] + (t - c[i]) * k })
}

#[cfg(windows)]
pub(crate) const HLSL: &str = "
cbuffer Air : register(b0) { row_major float4x4 vp; float4 a; float4 b; float4 c; float4 d; float4 e; };
Texture2D tex : register(t0); SamplerState smp : register(s0);
struct A { float3 p : POSITION; float2 uv : TEXCOORD; float4 c : COLOR; };
struct S { float4 p : SV_Position; float2 uv : U; float4 c : C; };
S dome(A i) { S o; float4 p = mul(vp, float4(i.p, 1)); o.p = float4(p.xy, p.w * 0.999999, p.w); o.uv = i.uv + d.xy; o.c = i.c; return o; }
float4 heaven(S i) : SV_Target { return float4(a.rgb * i.c.r + b.rgb * i.c.g + c.rgb * i.c.b, i.c.a); }
float4 cloud(S i) : SV_Target { float4 t = tex.Sample(smp, i.uv); return float4(t.rgb * a.rgb, t.a * i.c.a * a.a); }
float4 star(S i) : SV_Target { float4 t = tex.Sample(smp, i.uv); return float4(t.rgb * a.rgb * t.a, 1); }

struct F { float4 p : SV_Position; float2 n : N; };
F cover(uint i : SV_VertexID) { F o; float2 q = float2(i == 1 ? 3 : -1, i == 2 ? 3 : -1); o.p = float4(q, 0, 1); o.n = q; return o; }
float4 mist(float z, float2 n) {
  if (z >= 1) return 0;
  float w = e.y / (z - e.x);
  float far = e.z > 0 ? w * sqrt(1 + n.x * n.x * d.x * d.x + n.y * n.y * d.y * d.y) : (z - e.x) / e.y;
  float k = min(pow(saturate(far * c.y - c.x), c.z), c.w);
  return float4(lerp(a.rgb, b.rgb, k) * k, k);
}
Texture2DMS<float> many : register(t1); Texture2D<float> one : register(t2);
float4 fogm(F i) : SV_Target { float4 s = 0; int n = int(d.z); for (int k = 0; k < n; k++) s += mist(many.Load(int2(i.p.xy), k), i.n); return s / d.z; }
float4 fog1(F i) : SV_Target { return mist(one.Load(int3(i.p.xy, 0)), i.n); }

float4 film(F i) : SV_Target {
  float3 t = tex.Load(int3(i.p.xy, 0)).rgb; float l = dot(t, float3(0.2125, 0.7154, 0.0721));
  t = lerp(l, t, a.x);
  t = lerp(t, l * b.yzw, b.x);
  return float4(saturate(lerp(0.5, t * a.y, a.z)), 1);
}

struct M { float4 p : POSITION; float2 uv : TEXCOORD; float4 n : NORMAL; };
struct B { float4 p : SV_Position; float2 uv : U; float3 w : W; float3 n : N; };
B lit(M i) { B o; o.p = mul(vp, float4(i.p.xyz, 1)); o.uv = i.uv; o.w = i.p.xyz; o.n = i.n.xyz * 2 - 1; return o; }
float4 beam(B i) : SV_Target {
  float4 t = tex.Sample(smp, i.uv);
  clip(t.a - c.w);
  float3 v = i.w - a.xyz; float l = max(length(v), 1e-4); v /= l;
  float k = saturate(1 - l * l * b.w) * saturate((dot(v, b.xyz) - d.x) * d.y) * saturate(dot(normalize(i.n), -v));
  return float4(t.rgb * c.rgb * k, 0);
}

struct G { float3 p : POSITION; float2 uv : TEXCOORD; float4 c : COLOR; };
struct H { float4 p : SV_Position; float2 uv : U; float4 c : C; };
H grow(G i) { H o; float3 p = i.p; p.xy += d.xy * i.c.a * sin(d.z + (p.x + p.y) * 0.01); o.p = mul(vp, float4(p, 1)); o.uv = i.uv; o.c = i.c; return o; }
H drop(G i) { H o; o.p = mul(vp, float4(i.p, 1)); o.uv = i.uv; o.c = i.c; return o; }
float4 flake(H i) : SV_Target { float4 t = tex.Sample(smp, i.uv); return float4(t.rgb * a.rgb, saturate(t.a * a.a) * i.c.a); }
float4 moon(S i) : SV_Target { float4 t = tex.Sample(smp, i.uv); return float4(t.rgb * a.rgb, t.a * a.a); }
float3 bright(float2 uv, float lod) { float3 t = tex.SampleLevel(smp, uv, lod).rgb; return t * saturate((dot(t, float3(0.2125, 0.7154, 0.0721)) - a.x) / max(1 - a.x, 0.05)); }
float4 glow(F i) : SV_Target {
  float2 uv = float2(i.n.x + 1, 1 - i.n.y) / 2; float3 s = 0; float all = 0;
  for (int r = 0; r < 5; r++) {
    float far = 0.007 * pow(1.8, r), lod = max(log2(far * b.y * 0.4), a.z), w = 1.0 / (1 + r * 0.3);
    for (int k = 0; k < 10; k++) { float t = (k + r * 0.5) * 0.62832; float2 d = float2(cos(t), sin(t)); s += bright(uv + d * far * float2(b.x, 1), lod) * w; all += w; }
  }
  s *= a.y / all; return float4(s / (1 + s), 0);
}
float4 leaf(H i) : SV_Target { float4 t = tex.Sample(smp, i.uv); clip(t.a - c.w); return float4(t.rgb * i.c.rgb * (a.rgb + b.rgb), 1); }
";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_beam_lights_only_its_cone() {
        let b = Beam { pos: [0.0, 0.0, 100.0], dir: [0.0, 0.0, -1.0], radius: 200.0, fov: 90.0, color: [1.0; 3] };
        assert!((b.at([0.0, 0.0, 0.0]) - 0.75).abs() < 1e-5);
        assert!(b.at([50.0, 0.0, 0.0]) > 0.5 && b.at([95.0, 0.0, 0.0]) < 0.2 && b.at([120.0, 0.0, 0.0]) == 0.0);
        assert_eq!((b.at([0.0, 0.0, 200.0]), b.at([0.0, 0.0, -150.0])), (0.0, 0.0), "сзади и дальше радиуса");
    }
    #[test]
    fn fog_hides_what_is_far() {
        let f = Fog { near: [0.2; 3], far: [1.0, 0.5, 0.5], range: [0.0, 100.0, 1.0, 1.0] };
        assert_eq!((fogged([0.0; 3], &f, 0.0), fogged([0.0; 3], &f, 100.0)), ([0.0; 3], [1.0, 0.5, 0.5]));
    }
    #[test]
    fn drops_stay_around_the_camera_and_fall_down() {
        let f = Fall { speed: 400.0, spin: 0.0, size: [0.35, 2.0], turn: 0.0, tiles: [4, 2], snow: false, area: 1000.0, dense: 1.0, texture: String::new() };
        let s = Shower { fall: f.clone(), wind: [0.0; 2], tint: [1.0; 3], roof: None };
        let cam = Camera { target: [50_000.0, -30_000.0, 2_000.0], distance: 10.0, yaw: 0.3, pitch: 0.1, fov: 1.0, radius: 1.0 };
        let e = cam.eye();
        let v = s.drops(&cam, 3.0);
        assert!(v.len() > 1000 && v.iter().all(|d| (0..3).all(|k| (d.at[k] - e[k]).abs() <= 500.5) && d.tile < 8 && d.alpha > 0.0 && d.alpha <= 1.0));
        // Капля вытянута вниз; ветер её наклоняет.
        assert!(v.iter().all(|d| d.y[2] > 1.99 && d.x[2].abs() < 1e-3));
        let wind = Shower { wind: [1.0, 0.0], ..s.clone() }.drops(&cam, 3.0);
        assert!(wind.iter().all(|d| d.y[0] < -0.5 && d.y[2] > 1.0));
        // Через сотую долю секунды те же капли ниже на четыре единицы.
        let later = s.drops(&cam, 3.01);
        let moved = v.iter().filter(|a| later.iter().any(|b| (0..2).all(|k| (a.at[k] - b.at[k]).abs() < 0.02) && (a.at[2] - b.at[2] - 4.0).abs() < 0.05)).count();
        assert!(moved * 10 > v.len() * 8, "{moved} из {}", v.len());
        // Камера сдвинулась на шаг — почти все частицы остались на местах.
        let step = s.drops(&Camera { target: [50_010.0, -30_000.0, 2_000.0], ..cam }, 3.0);
        let same = v.iter().filter(|a| step.iter().any(|b| (0..3).all(|k| (a.at[k] - b.at[k]).abs() < 0.02))).count();
        assert!(same * 10 > v.len() * 9, "{same} из {}", v.len());
        // Чем быстрее падает, тем длиннее след.
        let fast = Shower { fall: Fall { speed: 800.0, ..f.clone() }, ..s.clone() }.drops(&cam, 3.0);
        assert!(fast[0].y[2] > v[0].y[2] * 1.5, "{:?} {:?}", fast[0].y, v[0].y);
        // Под крышей сухо, рядом с ней и над ней — нет.
        let [x, y] = Roof::square(&e);
        let roof = Roof { from: [x - 4, y - 4], side: 8, tops: vec![e[2] + 100.0; 64] };
        let dry = Shower { roof: Some(std::sync::Arc::new(roof.clone())), ..s.clone() }.drops(&cam, 3.0);
        assert!(dry.len() < v.len() && dry.iter().all(|d| !roof.covers(&d.at)));
        assert_eq!(dry.len(), v.iter().filter(|d| !roof.covers(&d.at)).count());
        assert!(roof.covers(&e) && !roof.covers(&[e[0], e[1], e[2] + 101.0]) && !roof.covers(&[e[0] + 300.0, e[1], e[2]]));
        // Снежинка повёрнута к камере.
        let snow = Shower { fall: Fall { snow: true, turn: 360.0, ..f }, ..s }.drops(&cam, 1.0);
        let look = cam.forward();
        assert!(snow.iter().all(|d| (0..3).map(|k| d.x[k] * look[k]).sum::<f32>().abs() < 1e-3));
    }
}
