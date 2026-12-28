//! Снег, пепел и мох, которые ложатся на предмет сверху. В CK это «Directional Material» у статики и записи `MATO`.
//!
//! Доказано на файлах игры и по самому шейдеру: 2 498 статик ссылаются на такой материал подзаписью `DNAM` «угол, материал»;
//! покрытие лежит там, где «нормаль · направление · прозрачность вершины − порог − сила · шум» больше нуля.
//! Предположения: порог — это `Falloff Bias` (у материалов «Light» он вдвое больше, чем у обычных, а угол тот же), угол статики
//! его только поднимает; направление со знаком минус значит то же, что с плюсом: оба встречаются у снега, который лежит сверху.
use crate::plugin::{cut, u32at};
use crate::session::{Key, Session};

#[derive(Clone, Debug, PartialEq)]
pub struct Dust {
    /// Сила шума на границе покрытия.
    pub scale: f32,
    pub bias: f32,
    /// На скольких единицах повторяются шум и текстура материала.
    pub noise: f32,
    pub wide: f32,
    pub dir: [f32; 3],
    /// Насколько видны неровности самой поверхности под покрытием.
    pub damp: f32,
    pub color: [f32; 3],
    /// Красит саму поверхность; иначе поверх неё рисуется вторая, со своим материалом.
    pub single: bool,
    /// Наибольший угол поверхности к направлению, в градусах.
    pub angle: f32,
    /// Откуда взять материал второй поверхности: модель и куски NIF прямо в записи.
    pub model: String,
    pub parts: Vec<Vec<u8>>,
}
impl Dust {
    /// Откуда сыплется: единичный вектор, всегда не вниз.
    pub fn up(&self) -> [f32; 3] {
        let l = self.dir.iter().map(|x| x * x).sum::<f32>().sqrt();
        if !(l > 1e-3 && l.is_finite()) { return [0.0, 0.0, 1.0] }
        let k = if self.dir[2] < 0.0 { -1.0 } else { 1.0 };
        self.dir.map(|x| x * k / l)
    }
    /// Порог для шейдера.
    pub fn limit(&self) -> f32 {
        self.bias.max(self.angle.clamp(0.0, 180.0).to_radians().cos())
    }
}
impl Session {
    /// Покрытие статики; `None` — его нет.
    pub fn dust(&self, stat: Key) -> Option<Dust> {
        let f = |d: &[u8], i: usize| if d.len() >= i * 4 + 4 { f32::from_bits(u32at(d, i * 4)) } else { 0.0 };
        let mut hit = None;
        let (p, h) = self.peek(stat, &mut |s, d| {
            if s == *b"DNAM" && d.len() >= 8 { hit = Some((f(d, 0), u32at(d, 4))) }
            hit.is_none()
        })?;
        let (angle, form) = hit.filter(|_| h.sig == *b"STAT")?;
        let k = self.global(p, form)?;
        let mut x = Dust { scale: 0.0, bias: 0.0, noise: 1.0, wide: 1.0, dir: [0.0, 0.0, 1.0], damp: 1.0, color: [0.0; 3], single: false, angle, model: String::new(), parts: vec![] };
        let mut full = false;
        let (_, h) = self.peek(k, &mut |s, d| {
            match &s {
                b"MODL" => x.model = crate::strings::decode(cut(d)),
                b"DNAM" => x.parts.push(d.to_vec()),
                b"DATA" if d.len() >= 28 => {
                    full = true;
                    (x.scale, x.bias) = (f(d, 0), f(d, 1));
                    // Ноль в размере означал бы деление на него.
                    (x.noise, x.wide) = (f(d, 2).abs().max(0.01), f(d, 3).abs().max(0.01));
                    x.dir = [f(d, 4), f(d, 5), f(d, 6)];
                    if d.len() >= 32 { x.damp = f(d, 7) }
                    if d.len() >= 48 { (x.color, x.single) = ([f(d, 8), f(d, 9), f(d, 10)], u32at(d, 44) & 1 != 0) }
                }
                _ => {}
            }
            true
        })?;
        (full && h.sig == *b"MATO").then_some(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{ActiveSpec, EOp, EVal};
    use crate::tree::Val;

    #[test]
    fn a_static_carries_its_snow() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        let (rock, snow) = (s.create(*b"STAT", "Rock").unwrap(), s.create(*b"MATO", "Snow").unwrap());
        assert_eq!(s.dust(rock), None);
        let f = |p: &str, x: f32| EOp::Set(format!("DirectionalMaterialData.{p}"), EVal::Val(Val::F32(x)));
        s.edit(snow, &[f("FalloffScale", 0.35), f("FalloffBias", 0.4), f("NoiseUVScale", 48.0), f("MaterialUVScale", 170.0), f("ProjectionVector.Z", -1.0), f("NormalDampener", 0.4), f("SinglePassColor.Blue", 0.5), EOp::Set("DirectionalMaterialData.SinglePass".into(), EVal::Val(Val::Int(1)))]).unwrap();
        s.edit(rock, &[EOp::Set("DirectionMaterial.Material".into(), EVal::Form(Some(snow)))]).unwrap();
        let d = s.dust(rock).unwrap();
        assert_eq!((d.scale, d.bias, d.noise, d.wide, d.damp, d.color, d.single, d.angle), (0.35, 0.4, 48.0, 170.0, 0.4, [0.0, 0.0, 0.5], true, 90.0));
        assert_eq!(d.up(), [0.0, 0.0, 1.0], "минус в направлении значит то же");
        // Угол 90° порога не меняет, 30° — поднимает.
        assert!(d.limit() == 0.4 && (Dust { angle: 30.0, ..d.clone() }.limit() - 0.866).abs() < 1e-3);
        assert_eq!(Dust { dir: [0.0; 3], ..d.clone() }.up(), [0.0, 0.0, 1.0]);
        // Та же модель со снегом и без — две разные картинки.
        let bare = s.create(*b"STAT", "Bare").unwrap();
        for k in [rock, bare] { s.edit(k, &[EOp::Add("Model".into()), EOp::Set("Model".into(), EVal::Val(Val::Str("rock.nif".into())))]).unwrap() }
        let (a, b) = (s.look(rock), s.look(bare));
        assert!(a.id != b.id && a.dust.is_some() && b.dust.is_none());
        // Чужая запись на месте материала покрытием не считается.
        s.edit(rock, &[EOp::Set("DirectionMaterial.Material".into(), EVal::Form(None))]).unwrap();
        assert_eq!(s.dust(rock), None);
    }
}
