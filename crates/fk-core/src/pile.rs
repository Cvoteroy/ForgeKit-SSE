//! Сборная статика: много неподвижных предметов одной моделью. В CK это «Static Collection».
//!
//! Запись — обычная статика, а не SCOL: таких записей нет ни в игре, ни в модах, и работают ли они в Skyrim, неизвестно.
//! Из чего собрана модель, записано в ней самой: имена её узлов — это основы частей.
use crate::place::Site;
use crate::plugin::{F_DELETED, F_PERSISTENT};
use crate::schema::schema;
use crate::session::{key, key_id, key_plugin, EOp, EVal, Key, Session};
use crate::tree::Val;
use crate::world::{Spot, F_DISABLED};
use anyhow::{ensure, Context, Result};

/// Одна часть: основа и место относительно сборки.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub base: Key,
    pub spot: Spot,
}
/// Что записывается в статику сборки.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub model: String,
    pub bounds: [[f32; 3]; 2],
    /// Модели для дальней земли по уровням; пустая строка — уровня нет.
    pub far: [String; 4],
    /// Как сборка входит в построение навмеша; `None` — оставить прежние флаги.
    pub nav: Option<u32>,
}
/// Флаги записи статики: своя дальняя модель, препятствие и «NavMesh Generation Import Option».
pub const HAS_FAR: u32 = 1 << 15;
pub const OBSTACLE: u32 = 1 << 25;
pub const NAV_SKIP: u32 = 1 << 26;
pub const NAV_BOX: u32 = 1 << 27;
pub const NAV_GROUND: u32 = 1 << 30;
/// Под имя модели одного уровня в записи отведено столько байт.
const FAR_NAME: usize = 260;

impl Session {
    /// Модели статики для дальней земли, по уровням.
    pub fn far_of(&self, k: Key) -> [String; 4] {
        let Ok((_, d)) = self.decode_winner(k) else { return Default::default() };
        std::array::from_fn(|i| match crate::tree::find(&d.nodes, &format!("DistantLOD.Level{i}")).and_then(|n| n.val()) {
            Some(Val::Str(t)) => t.clone(),
            _ => String::new(),
        })
    }
    /// Правки, которые задают статике дальние модели; пустые строки убирают их.
    fn far_ops(&self, k: Key, far: &[String; 4]) -> Result<Vec<EOp>> {
        ensure!(far.iter().all(|f| f.len() < FAR_NAME), t!("слишком длинное имя дальней модели"));
        let any = far.iter().any(|f| !f.is_empty());
        let had = self.decode_winner(k).is_ok_and(|(_, d)| crate::tree::find(&d.nodes, "DistantLOD.Level0").is_some_and(|n| n.val().is_some()));
        let mut ops = if any && !had { vec![EOp::Add("DistantLOD".into())] } else { vec![] };
        if any || had { ops.extend(far.iter().enumerate().map(|(i, f)| EOp::Set(format!("DistantLOD.Level{i}"), EVal::Val(Val::Str(f.clone()))))) }
        Ok(ops)
    }
    /// Флаг «Has Distant LOD»: без него игра и CK дальние модели не берут. В игре он стоит у всех 824 статик с ними.
    /// Ставится по самим полям после любой их правки.
    pub(crate) fn mark_far(&mut self, k: Key) -> Result<()> {
        let mut r = (*self.ensure_active(k)?).clone();
        let on = if self.far_of(k).iter().any(|f| !f.is_empty()) { HAS_FAR } else { 0 };
        if r.h.flags & HAS_FAR != on {
            r.h.flags = r.h.flags & !HAS_FAR | on;
            self.put(k, Some(r));
        }
        Ok(())
    }
    /// Задать статике дальние модели: «Specify distant LOD meshes…» в CK.
    pub fn set_far(&mut self, k: Key, far: &[String; 4]) -> Result<()> {
        ensure!(self.sig_of(k) == Some(*b"STAT"), t!("дальние модели бывают только у статики"));
        self.txn(tf!("{}: дальние модели", self.describe(k)), None, |s| {
            let ops = s.far_ops(k, far)?;
            s.apply_ops(k, &ops)?;
            s.mark_far(k)
        })
    }
    /// Записать в статику новую модель, габариты и всё, что из них следует.
    fn dress_in(&mut self, b: Key, body: &Body) -> Result<()> {
        let mut ops = vec![EOp::Set("Model".into(), EVal::Val(Val::Str(body.model.clone())))];
        for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
            for (side, v) in [(1, body.bounds[0][i].floor()), (2, body.bounds[1][i].ceil())] {
                ops.push(EOp::Set(format!("Bounds.{axis}{side}"), EVal::Val(Val::Int(v.clamp(-32768.0, 32767.0) as i64))));
            }
        }
        ops.extend(self.far_ops(b, &body.far)?);
        self.apply_ops(b, &ops)?;
        self.mark_far(b)?;
        let mut r = (*self.ensure_active(b)?).clone();
        if let Some(n) = body.nav { r.h.flags = r.h.flags & !(OBSTACLE | NAV_SKIP | NAV_BOX | NAV_GROUND) | n }
        self.put(b, Some(r));
        Ok(())
    }
    /// Дать сборке модель, собранную заново: все её копии в мире меняются сразу.
    pub fn repile(&mut self, b: Key, body: &Body) -> Result<()> {
        ensure!(self.sig_of(b) == Some(*b"STAT"), t!("это не статика"));
        self.txn(tf!("{}: пересобрать модель", self.describe(b)), None, |s| s.dress_in(b, body))
    }
    /// Имя записи, которое не зависит от порядка загрузки: «Skyrim.esm|01AB23».
    pub fn stable(&self, k: Key) -> String {
        format!("{}|{:06X}", self.plugin(key_plugin(k)).name, key_id(k))
    }
    pub fn from_stable(&self, s: &str) -> Option<Key> {
        let (p, id) = s.split_once('|')?;
        let i = (0..=self.active.idx).find(|i| self.plugin(*i).name.eq_ignore_ascii_case(p))?;
        Some(key(i, u32::from_str_radix(id, 16).ok()?)).filter(|k| self.exists(*k))
    }
    /// Почему объект нельзя вобрать в сборную статику: вместе с ним пропало бы то, что есть только у него.
    pub fn unpilable(&self, k: Key) -> Option<String> {
        let Some(p) = self.placed(k) else { return Some(t!("это не размещённый объект").into()) };
        let Some(b) = p.base.filter(|b| self.sig_of(*b) == Some(*b"STAT")) else { return Some(t!("это не статика").into()) };
        if p.flags & (F_DISABLED | F_DELETED) != 0 { return Some(t!("объект выключен").into()) }
        if p.flags & F_PERSISTENT != 0 || !self.dependents(&[k]).is_empty() { return Some(t!("на объект ссылаются").into()) }
        let l = self.look(b);
        if l.path.is_empty() { return Some(t!("у основы нет модели").into()) }
        if l.class.marker() { return Some(t!("это метка редактора").into()) }
        let mut swaps = false;
        self.peek(b, &mut |s, _| { swaps |= s == *b"MODS"; !swaps });
        if swaps { return Some(t!("у основы замена текстур").into()) }
        // Всё, кроме основы, места и размера, — свои настройки объекта.
        let mut own = None;
        self.peek(k, &mut |s, _| { if !matches!(&s, b"NAME" | b"DATA" | b"XSCL") { own = Some(s) } own.is_none() });
        own.map(|s| {
            let name = schema().get(*b"REFR").and_then(|r| r.items.iter().find(|i| i.first_sig() == s)).map_or(crate::sig_str(s), |i| i.label().to_string());
            tf!("у объекта свои настройки: {name}")
        })
    }
    /// Заменить объекты одним: новая статика с этой моделью и границами встаёт в `spot`, исходные убираются.
    pub fn pile(&mut self, keys: &[Key], edid: &str, body: &Body, spot: Spot) -> Result<Key> {
        ensure!(keys.len() > 1, t!("для сборки нужны хотя бы два объекта"));
        if let Some((k, why)) = keys.iter().find_map(|k| Some((k, self.unpilable(*k)?))) { anyhow::bail!("{}: {why}", self.describe_nested(*k)) }
        self.check_edid(edid)?;
        let to = self.site_of(keys)?;
        self.txn(tf!("Собрать в одну статику ({})", keys.len()), None, |s| {
            let b = s.create_in(*b"STAT", edid, None)?;
            s.apply_ops(b, &[EOp::Add("Model".into())])?;
            s.dress_in(b, body)?;
            let k = s.place_in(b, to, spot, None)?;
            s.erase_in(keys)?;
            Ok(k)
        })
    }
    /// Почему у объекта нельзя заменить модель своей копией.
    pub fn unshapable(&self, k: Key) -> Option<String> {
        let Some(p) = self.placed(k) else { return Some(t!("это не размещённый объект").into()) };
        let Some(b) = p.base.filter(|b| self.sig_of(*b) == Some(*b"STAT")) else { return Some(t!("это не статика").into()) };
        let l = self.look(b);
        if l.path.is_empty() { return Some(t!("у основы нет модели").into()) }
        l.class.marker().then(|| t!("это метка редактора").into())
    }
    /// Дать объектам свои модели: у каждого основой становится копия прежней с этим файлом. Прежние записи не меняются.
    pub fn reshape(&mut self, list: &[(Key, String)]) -> Result<Vec<Key>> {
        ensure!(!list.is_empty(), t!("нечего менять"));
        if let Some((k, why)) = list.iter().find_map(|x| Some((x.0, self.unshapable(x.0)?))) { anyhow::bail!("{}: {why}", self.describe_nested(k)) }
        let bases: Vec<Key> = list.iter().filter_map(|x| self.placed(x.0)?.base).collect();
        self.txn(tf!("Сгладить стык моделей ({})", list.len()), None, |s| {
            let new = s.duplicate_in(&bases)?;
            for ((k, model), b) in list.iter().zip(&new) {
                s.apply_ops(*b, &[EOp::Set("Model".into(), EVal::Val(Val::Str(model.clone())))])?;
                s.ensure_active(*k)?;
                s.apply_ops(*k, &[EOp::Set("Base".into(), EVal::Form(Some(*b)))])?;
            }
            Ok(new)
        })
    }
    /// Разобрать сборку обратно на части. Сама статика остаётся: ею могут пользоваться в других местах.
    pub fn unpile(&mut self, k: Key, parts: &[(Key, Spot)]) -> Result<Vec<Key>> {
        ensure!(!parts.is_empty(), t!("модель не сборная: частей в ней нет"));
        let to = self.site_of(&[k])?;
        self.txn(tf!("Разобрать сборную статику ({})", parts.len()), None, |s| {
            let v = parts.iter().map(|p| s.place_in(p.0, to, p.1, None)).collect::<Result<Vec<_>>>()?;
            s.erase_in(&[k])?;
            Ok(v)
        })
    }
    /// Куда ставить новое: туда же, где стоят эти объекты.
    fn site_of(&self, keys: &[Key]) -> Result<Site> {
        let mut to = None;
        for k in keys {
            let c = self.placed(*k).context(t!("это не размещённый объект"))?.cell;
            let s = self.world_of(c).map_or(Site::Cell(c), Site::World);
            ensure!(*to.get_or_insert(s) == s, t!("объекты стоят в разных местах"));
        }
        to.context(t!("это не размещённый объект"))
    }
}
