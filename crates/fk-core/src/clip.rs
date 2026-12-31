//! Элементы списков: скопировать условие, эффект или предмет из одной записи в другую, поменять порядок. В CK это правая кнопка
//! в списке условий и кнопки «Move Up», «Move Down».
use crate::edit::Op;
use crate::plugin::Sub;
use crate::schema::{Item, Ty};
use crate::session::{key_plugin, EOp, EVal, Key, Session};
use crate::tree::{find, Kind, Node, Val};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;

/// Скопированный элемент. Ссылки в нём — ключи всей сборки, поэтому его можно вставить и в другой плагин.
#[derive(Clone, Debug)]
pub struct Clip {
    /// Последнее имя списка: «Conditions», «Effects». Вставить можно только в такой же.
    pub list: String,
    make: Make,
    subs: Vec<Sub>,
    /// Подзапись, смещение и запись, на которую ссылаются.
    forms: Vec<(usize, usize, Option<Key>)>,
    /// Строки, у которых в локализованном плагине вместо текста номер: подзапись и текст. `None` — текст уже лежит в самих байтах.
    texts: Vec<(usize, Option<String>)>,
}
/// Из чего состоит элемент списка. Одного имени мало: «Effects» есть и у заклинания, и у перка, а подзаписи в них разные.
#[derive(Clone, Copy, Debug)]
enum Make {
    Subs(&'static Item),
    Bytes(&'static Ty),
}
impl Make {
    fn of(n: &Node) -> Option<Make> {
        match &n.kind {
            Kind::List(i) => Some(Make::Subs(i)),
            Kind::Array(t, _) => Some(Make::Bytes(t)),
            Kind::Missing(Item::Sub { field, .. }) => if let Ty::Array(t) = &field.ty { Some(Make::Bytes(t)) } else { None },
            _ => None,
        }
    }
    fn same(self, o: Make) -> bool {
        match (self, o) {
            // Сами списки зовутся по-разному («Conditions» и «MatchConditions»), а внутри у них одно и то же: сравнивается содержимое.
            (Make::Subs(Item::Repeat { items: a, .. }), Make::Subs(Item::Repeat { items: b, .. })) => a == b,
            (Make::Bytes(a), Make::Bytes(b)) => std::ptr::eq(a, b) || a == b,
            _ => false,
        }
    }
}
/// Имя списка без пути и номеров: `Effects[1].Conditions` → `Conditions`.
fn tail(path: &str) -> &str {
    let p = path.rsplit('.').next().unwrap_or(path);
    let p = p.split('[').next().unwrap_or(p);
    // Условия устроены одинаково, как бы ни назывался список: у фазы сцены это «CompletionConditions».
    if p.ends_with("Conditions") { "Conditions" } else { p }
}
fn parent(path: &str) -> Option<(&str, usize)> {
    let (p, i) = path.strip_suffix(']')?.rsplit_once('[')?;
    Some((p, i.parse().ok()?))
}
/// Можно ли двигать и копировать элементы этого списка: порядок в них ни с чем больше не связан.
pub fn loose(sig: crate::Sig, path: &str) -> bool {
    let list = tail(path);
    if matches!(list, "Conditions" | "Keywords") { return true }
    // Списки текстур при моделях — не правка автора, а выжимка из файла модели.
    if list.ends_with("Textures") { return false }
    match &sig {
        // У квеста, сцены и пакета номера элементов записаны в других местах, у набора шагов рядом со списком пять счётчиков.
        b"QUST" | b"SCEN" | b"PACK" | b"NAVM" | b"NAVI" | b"LAND" | b"FSTS" => false,
        // Дерево перков связано линиями по номерам узлов: его правит окно созвездия. Номер реплики стоит в имени файла озвучки.
        b"AVIF" => list != "PerkTree",
        b"INFO" => list != "Responses",
        // Место и есть номер: слот тела, фонема, вид движения. У частей тела и головы номер записан ещё и внутри, и в открытых модах он
        // равен месту во всех 167 случаях; на номер маски окраски ссылаются NPC.
        b"RACE" => !matches!(list, "BipedObjectNames" | "PhonemeTargetNames" | "MovementTypeNames" | "Parts" | "HeadParts" | "TintMasks"),
        // Место — номер слоя облаков; у эффекта экрана — порядок по времени; у мира — место ячейки в сетке.
        b"WTHR" => list != "CloudColors",
        b"IMAD" => false,
        // Номер слоя окраски — ссылка на маску расы: двух слоёв с одним номером у NPC не бывает (194 из 194 в чужих модах).
        b"NPC_" => list != "Tints",
        b"WRLD" => !matches!(list, "Offsets" | "CellHeights" | "LargeReferences" | "References"),
        _ => true,
    }
}

impl Clip {
    /// Подходит ли скопированное этому списку: `n` — его узел, `list` — путь к нему.
    pub fn fits(&self, n: &Node, list: &str) -> bool {
        self.list == tail(list) && Make::of(n).is_some_and(|m| m.same(self.make))
    }
}
impl Session {
    /// Скопировать элемент списка записи, как она выглядит в игре.
    pub fn lift(&self, k: Key, path: &str) -> Result<Clip> {
        let (up, _) = parent(path).context(t!("скопировать можно только элемент списка"))?;
        let (plugin, d) = self.decode_winner(k)?;
        let (list, n) = (find(&d.nodes, up).context(t!("такого списка нет"))?, find(&d.nodes, path).context(t!("в списке нет такого места"))?);
        let all = self.rec(k, plugin).context(t!("запись не найдена"))?.subs()?;
        let (subs, from, cut) = match &list.kind {
            Kind::List(_) => (all[n.loc.sub..n.loc.sub_end].to_vec(), n.loc.sub, 0),
            Kind::Array(..) => {
                let s = &all[n.loc.sub];
                (vec![Sub { sig: s.sig, data: s.data[n.loc.off..n.loc.off + n.loc.len].to_vec() }], n.loc.sub, n.loc.off)
            }
            _ => bail!(t!("скопировать можно только элемент списка")),
        };
        let mut c = Clip { list: tail(up).into(), make: Make::of(list).context(t!("такого списка нет"))?, subs, forms: vec![], texts: vec![] };
        fn walk(n: &Node, f: &mut dyn FnMut(&Node)) {
            f(n);
            n.children.iter().for_each(|x| walk(x, f));
        }
        walk(n, &mut |x| match &x.kind {
            Kind::Leaf(Ty::Form(_), Val::Form(v)) => c.forms.push((x.loc.sub - from, x.loc.off - cut, self.global(plugin, *v).filter(|_| *v != 0))),
            Kind::Leaf(Ty::LStr, Val::LStr(_, t)) => c.texts.push((x.loc.sub - from, Some(t.clone().unwrap_or_default()))),
            Kind::Leaf(Ty::LStr, Val::Str(_)) => c.texts.push((x.loc.sub - from, None)),
            _ => {}
        });
        Ok(c)
    }
    /// Вставить скопированное в список по порядку, начиная с места `at`; за концом списка — в конец.
    pub fn lay(&mut self, k: Key, list: &str, at: usize, clips: &[Clip]) -> Result<()> {
        self.lay_many(k, &[(list.to_owned(), at)], clips)
    }
    /// Вставка в одинаковые списки нескольких алиасов за один шаг отмены.
    pub fn lay_many(&mut self, k: Key, lists: &[(String, usize)], clips: &[Clip]) -> Result<()> {
        ensure!(!lists.is_empty() && !clips.is_empty(), t!("ничего не скопировано"));
        let (_, d) = self.decode_winner(k)?;
        for (list, _) in lists {
            ensure!(self.sig_of(k).is_some_and(|g| loose(g, list)), t!("порядок этого списка связан с номерами: добавляйте элементы по одному"));
            let to = find(&d.nodes, list).context(t!("такого списка нет"))?;
            for c in clips {
                ensure!(c.list == tail(list), tf!("скопировано из списка «{}», а это «{}»", c.list, tail(list)));
                ensure!(c.fits(to, list), t!("у этого списка то же имя, но элементы в нём устроены иначе"));
            }
        }
        self.txn(tf!("{}: вставить ({})", self.describe(k), clips.len()), None, |s| {
            for (list, at) in lists {
                s.lay_in(k, list, *at, clips)?;
            }
            Ok(())
        })
    }
    /// У каждого участника дублируется его собственный элемент.
    pub fn twin_many(&mut self, k: Key, paths: &[String]) -> Result<()> {
        self.txn(tf!("{}: вставить ({})", self.describe(k), paths.len()), None, |s| {
            for path in paths {
                let (list, i) = path.strip_suffix(']').and_then(|p| p.rsplit_once('[')).context(t!("такого списка нет"))?;
                ensure!(s.sig_of(k).is_some_and(|g| loose(g, list)), t!("порядок этого списка связан с номерами: добавляйте элементы по одному"));
                let clip = s.lift(k, path)?;
                s.lay_in(k, list, i.parse::<usize>()?.saturating_add(1), &[clip])?;
            }
            Ok(())
        })
    }
    /// То же внутри начатой правки и без вопроса, связан ли порядок списка с номерами: номера поправит тот, кто зовёт.
    pub(crate) fn lay_in(&mut self, k: Key, list: &str, at: usize, clips: &[Clip]) -> Result<()> {
        self.ensure_active(k)?;
        // Новый мастер-файл сдвигает номера, поэтому сначала все мастера, потом номера.
        let need: BTreeSet<u16> = clips.iter().flat_map(|c| &c.forms).filter_map(|f| f.2).map(key_plugin).collect();
        self.add_masters(&need)?;
        let (texts, sig) = (self.localized_active(), self.sig_of(k).unwrap());
        for (i, c) in clips.iter().enumerate() {
            let mut subs = c.subs.clone();
            // В локализованном плагине на месте текста номер, и у каждой копии он свой: иначе правка одной меняла бы обе.
            for (sub, text) in &c.texts {
                let x = &mut subs[*sub];
                if texts {
                    let t = text.clone().unwrap_or_else(|| crate::strings::decode(crate::plugin::cut(&x.data)));
                    x.data = if t.is_empty() { vec![0; 4] } else { self.new_string(sig, x.sig, t) };
                } else if let Some(t) = text {
                    x.data = [t.as_bytes(), b"\0"].concat();
                }
            }
            for (sub, off, to) in &c.forms {
                let id = to.map_or(0, |t| self.local(t).unwrap());
                subs[*sub].data[*off..*off + 4].copy_from_slice(&id.to_le_bytes());
                if let Some(t) = to { self.keep_target(k, list, *t)? }
            }
            self.edit_raw(k, &Op::Insert(list.into(), at.saturating_add(i), subs))?;
        }
        Ok(())
    }
    /// Добавить расе атаку с этим событием. Место новой — после всех, и тех, у которых события нет.
    pub fn add_attack(&mut self, k: Key, event: &str) -> Result<()> {
        let n = find(&self.decode_winner(k)?.1.nodes, "Attacks").map_or(0, |n| n.children.len());
        self.edit(k, &[EOp::Add("Attacks".into()), EOp::Set(format!("Attacks[{n}].AttackEvent"), EVal::Val(Val::Str(event.into())))])
    }
    /// Поставить элемент списка на другое место.
    pub fn shift_item(&mut self, k: Key, path: &str, to: usize) -> Result<()> {
        self.edit(k, &[EOp::Move(path.into(), to)])
    }
}
