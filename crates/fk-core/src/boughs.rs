//! Деревья анимаций (`IDLE`), путей камеры (`CPTH`) и менеджера сюжетов (`SMEN`, `SMBN`, `SMQN`): у записи есть родитель и предыдущий сосед.
//!
//! Известно из описания формата: первое число — родитель (у анимаций корнем служит действие `AACT`), второе — сосед перед ней.
//! Предположение: если предыдущая одна у нескольких записей, ближе к ней стоит загруженная позже — так получилось бы при вставке по одной.
use crate::plugin::u32at;
use crate::session::{EOp, EVal, Key, Session};
use crate::tree::Val;
use crate::Sig;
use anyhow::{ensure, Result};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Debug, Default)]
pub struct Grove {
    /// Дети по порядку; ключ `None` — записи без родителя.
    pub kids: FxHashMap<Option<Key>, Vec<Key>>,
    /// Родитель и предыдущая, как записано.
    pub kin: FxHashMap<Key, (Option<Key>, Option<Key>)>,
    /// Что в порядке не так.
    pub odd: FxHashMap<Key, String>,
}
const LOOSE: &str = "DataUnused.Flags";
/// Поля с родителем и предыдущей: у двух типов записей они названы по-разному.
pub(crate) fn paths(sig: Sig) -> Option<[&'static str; 2]> {
    match &sig {
        b"IDLE" => Some(["Animations.Parent", "Animations.Previous"]),
        b"CPTH" => Some(["CameraPaths.Parent", "CameraPaths.Previous"]),
        b"SMEN" | b"SMBN" | b"SMQN" => Some(["ParentNode", "PreviousNode"]),
        _ => None,
    }
}
/// Записи каких типов стоят в одном дереве с этой.
pub fn family(sig: Sig) -> &'static [Sig] {
    const STORY: &[Sig] = &[*b"SMEN", *b"SMBN", *b"SMQN"];
    const IDLES: &[Sig] = &[*b"IDLE"];
    const PATHS: &[Sig] = &[*b"CPTH"];
    match &sig {
        b"IDLE" => IDLES,
        b"CPTH" => PATHS,
        b"SMEN" | b"SMBN" | b"SMQN" => STORY,
        _ => &[],
    }
}
/// Может ли такая запись лежать внутри другой.
pub fn fits(sig: Sig, up: Sig) -> bool {
    match &sig {
        b"IDLE" => matches!(&up, b"IDLE" | b"AACT"),
        b"CPTH" => up == *b"CPTH",
        b"SMBN" | b"SMQN" => matches!(&up, b"SMEN" | b"SMBN"),
        _ => false,
    }
}
/// События менеджера сюжетов стоят в корне и места не меняют; ветки и узлы без родителя игра не найдёт.
fn rooted(sig: Sig) -> bool {
    matches!(&sig, b"SMBN" | b"SMQN")
}
/// Расставить соседей по цепочке «кто за кем».
fn ordered(v: &[Key], prev: impl Fn(Key) -> Option<Key>, odd: &mut FxHashMap<Key, String>) -> Vec<Key> {
    let set: FxHashSet<Key> = v.iter().copied().collect();
    let mut next: FxHashMap<Option<Key>, Vec<Key>> = FxHashMap::default();
    for k in v {
        let p = prev(*k);
        if p.is_some_and(|p| !set.contains(&p)) { odd.insert(*k, t!("предыдущая стоит в другой ветви").into()); }
        next.entry(p.filter(|p| set.contains(p))).or_default().push(*k);
    }
    for (p, l) in &mut next {
        // Последней выходит первая из стопки, поэтому порядок обратный желаемому.
        l.sort_unstable();
        if p.is_none() { l.reverse() }
        if p.is_some() && l.len() > 1 { l.iter().for_each(|k| { odd.insert(*k, t!("та же предыдущая, что и у другой: порядок неоднозначен").into()); }) }
    }
    let (mut out, mut stack) = (vec![], next.remove(&None).unwrap_or_default());
    while let Some(k) = stack.pop() {
        out.push(k);
        stack.extend(next.remove(&Some(k)).unwrap_or_default());
    }
    // Остались только те, кто ссылается друг на друга по кругу.
    let mut rest: Vec<Key> = next.into_values().flatten().collect();
    rest.sort_unstable();
    for k in rest { odd.insert(k, t!("соседи ссылаются друг на друга по кругу").into()); out.push(k) }
    out
}
impl Grove {
    pub fn of(&self, up: Option<Key>) -> &[Key] {
        self.kids.get(&up).map_or(&[], |v| v)
    }
    pub fn parent(&self, k: Key) -> Option<Key> {
        self.kin.get(&k).and_then(|x| x.0)
    }
    /// Сосед выше и ниже.
    pub fn beside(&self, k: Key) -> [Option<Key>; 2] {
        let v = self.of(self.parent(k));
        let Some(i) = v.iter().position(|x| *x == k) else { return [None; 2] };
        [i.checked_sub(1).map(|i| v[i]), v.get(i + 1).copied()]
    }
    /// Предки от ближайшего.
    pub fn trail(&self, k: Key) -> Vec<Key> {
        let mut v: Vec<Key> = vec![];
        let mut at = k;
        while let Some(p) = self.parent(at).filter(|p| *p != k && !v.contains(p)) { v.push(p); at = p }
        v
    }
}
impl Session {
    /// Родитель и предыдущая записи.
    fn kin(&self, k: Key) -> Option<(Option<Key>, Option<Key>)> {
        let mut raw = [0u32; 2];
        // У узлов менеджера сюжетов родитель и предыдущий лежат порознь.
        let story = family(self.sig_of(k)?).len() > 1;
        let (p, _) = self.peek(k, &mut |s, d| {
            match &s {
                b"ANAM" if !story && d.len() >= 8 => { raw = [u32at(d, 0), u32at(d, 4)]; return false }
                b"PNAM" if story && d.len() >= 4 => raw[0] = u32at(d, 0),
                b"SNAM" if story && d.len() >= 4 => { raw[1] = u32at(d, 0); return false }
                _ => {}
            }
            true
        })?;
        let [a, b] = raw.map(|f| if f == 0 { None } else { self.global(p, f) });
        Some((a, b))
    }
    /// Всё дерево записей этого типа.
    pub fn grove(&self, sig: Sig) -> Grove {
        let mut g = Grove::default();
        let all: Vec<Key> = self.rows.iter().filter(|r| r.alive && family(sig).contains(&r.sig)).map(|r| r.key).collect();
        let mut by: FxHashMap<Option<Key>, Vec<Key>> = FxHashMap::default();
        for k in all {
            let x = self.kin(k).unwrap_or_default();
            g.kin.insert(k, x);
            // Потерянный родитель: ветвь всё равно нужно где-то показать.
            let up = x.0.filter(|p| self.exists(*p));
            if up != x.0 { g.odd.insert(k, t!("родителя нет среди загруженных записей").into()); }
            by.entry(up).or_default().push(k);
        }
        for (up, v) in by {
            let kin = &g.kin;
            let v = ordered(&v, |k| kin[&k].1, &mut g.odd);
            g.kids.insert(up, v);
        }
        g
    }
    /// Поставить запись под этого родителя сразу после `after` (`None` — первой). Соседи перешиваются сами, всё одной отменой.
    pub fn graft(&mut self, k: Key, parent: Option<Key>, after: Option<Key>) -> Result<()> {
        let sig = self.sig_of(k).unwrap_or_default();
        ensure!(paths(sig).is_some(), t!("у записей этого типа нет дерева"));
        ensure!(sig != *b"SMEN", t!("события менеджера сюжетов стоят в корне"));
        match parent.map(|p| self.sig_of(p).unwrap_or_default()) {
            Some(p) => ensure!(fits(sig, p), t!("такая запись родителем быть не может")),
            None => ensure!(!rooted(sig), t!("узел добавляется в событие или ветку")),
        }
        let g = self.grove(sig);
        ensure!(parent != Some(k) && !parent.is_some_and(|p| g.trail(p).contains(&k)), t!("ветвь нельзя перенести внутрь неё самой"));
        ensure!(after != Some(k) && after.is_none_or(|a| g.of(parent).contains(&a)), t!("этой записи нет среди соседей"));
        if g.parent(k) == parent && g.beside(k)[0] == after && g.kin[&k].1 == after { return Ok(()) }
        self.txn(tf!("{}: место в дереве", self.describe(k)), None, |s| {
            s.unlink_bough(&g, k)?;
            // Тот, кто стоял сразу после нового места, теперь идёт за нами.
            let v: Vec<Key> = g.of(parent).iter().copied().filter(|x| *x != k).collect();
            let at = after.map_or(0, |a| v.iter().position(|x| *x == a).unwrap() + 1);
            if let Some(n) = v.get(at) { s.set_kin(*n, parent, Some(k))? }
            s.set_kin(k, parent, after)
        })
    }
    /// Копия записи дерева встаёт сразу за оригиналом. Иначе за одной предыдущей стояли бы двое, и порядок стал бы неясным.
    pub(crate) fn seat_twin(&mut self, g: &Grove, k: Key, twin: Key) -> Result<()> {
        let parent = g.parent(k);
        let v = g.of(parent);
        if let Some(n) = v.iter().position(|x| *x == k).and_then(|i| v.get(i + 1)) { self.set_kin(*n, parent, Some(twin))? }
        self.set_kin(twin, parent, Some(k))
    }
    /// Соседи, которые шли за этой записью, пойдут за её предыдущей.
    fn unlink_bough(&mut self, g: &Grove, k: Key) -> Result<()> {
        let (up, prev) = g.kin[&k];
        let next: Vec<Key> = g.kin.iter().filter(|x| x.1 .1 == Some(k) && *x.0 != k).map(|x| *x.0).collect();
        for n in next { self.set_kin(n, g.kin[&n].0.or(up), prev.filter(|p| *p != n))? }
        Ok(())
    }
    fn set_kin(&mut self, k: Key, parent: Option<Key>, prev: Option<Key>) -> Result<()> {
        let [a, b] = paths(self.sig_of(k).unwrap_or_default()).unwrap();
        let mut ops = vec![EOp::Set(a.into(), EVal::Form(parent)), EOp::Set(b.into(), EVal::Form(prev))];
        // Флаг «Loose» — «без родителя»: так у всех 357 анимаций в модах, собранных в CK.
        if self.sig_of(k) == Some(*b"IDLE") {
            let f = self.int_at(k, LOOSE).unwrap_or(0);
            ops.push(EOp::Set(LOOSE.into(), EVal::Val(Val::Int(if parent.is_none() { f | 1 } else { f & !1 }))));
        }
        self.apply_ops(k, &ops)
    }
    /// Новая запись в этом месте дерева.
    pub fn sprout(&mut self, sig: Sig, edid: &str, parent: Option<Key>, after: Option<Key>) -> Result<Key> {
        ensure!(paths(sig).is_some() && sig != *b"SMEN", t!("у записей этого типа нет дерева"));
        if rooted(sig) { ensure!(parent.and_then(|p| self.sig_of(p)).is_some_and(|p| fits(sig, p)), t!("узел добавляется в событие или ветку")) }
        self.check_edid(edid)?;
        let g = self.grove(sig);
        ensure!(after.is_none_or(|a| g.of(parent).contains(&a)), t!("этой записи нет среди соседей"));
        self.txn(tf!("Создать {edid}"), None, |s| {
            let k = s.create_in(sig, edid, None)?;
            let v = g.of(parent);
            if let Some(n) = v.get(after.map_or(0, |a| v.iter().position(|x| *x == a).unwrap() + 1)) { s.set_kin(*n, parent, Some(k))? }
            s.set_kin(k, parent, after)?;
            Ok(k)
        })
    }
    /// Кого перешить, когда эти записи исчезнут: соседу — новую предыдущую.
    pub(crate) fn boughs_after(&self, gone: &FxHashSet<Key>) -> Vec<(Key, [Option<Key>; 2])> {
        let mut out = vec![];
        for sig in [*b"IDLE", *b"CPTH", *b"SMEN"] {
            if !gone.iter().any(|k| self.sig_of(*k).is_some_and(|s| family(sig).contains(&s))) { continue }
            let g = self.grove(sig);
            for (k, (up, prev)) in &g.kin {
                if gone.contains(k) || !prev.is_some_and(|p| gone.contains(&p)) { continue }
                let mut p = *prev;
                let mut left = gone.len();
                while let Some(x) = p.filter(|x| gone.contains(x) && left > 0) { p = g.kin.get(&x).and_then(|x| x.1); left -= 1 }
                out.push((*k, [*up, p.filter(|x| !gone.contains(x))]));
            }
        }
        out
    }
    pub(crate) fn mend_boughs(&mut self, v: Vec<(Key, [Option<Key>; 2])>) -> Result<()> {
        v.into_iter().try_for_each(|(k, [up, prev])| self.set_kin(k, up, prev))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ActiveSpec;

    fn setup() -> (tempfile::TempDir, Session) {
        let t = tempfile::tempdir().unwrap();
        let s = Session::load(t.path(), &[], ActiveSpec::New { name: "My.esp".into(), light: false, version: 1.7 }, "english").unwrap();
        (t, s)
    }
    #[test]
    fn neighbours_are_ordered_by_the_chain() {
        let prev: FxHashMap<Key, Option<Key>> = [(5, None), (1, Some(5)), (3, Some(1)), (2, Some(1)), (9, Some(3)), (7, Some(70)), (20, Some(21)), (21, Some(20))].into_iter().collect();
        let mut odd = FxHashMap::default();
        let v = ordered(&[1, 2, 3, 5, 7, 9, 20, 21], |k| prev[&k], &mut odd);
        // 3 загружена позже 2, поэтому ближе к общей предыдущей; потерявшая соседа идёт отдельно; кольцо — в конце.
        assert_eq!(v, [5, 1, 3, 9, 2, 7, 20, 21]);
        let mut who: Vec<Key> = odd.into_keys().collect();
        who.sort_unstable();
        assert_eq!(who, [2, 3, 7, 20, 21]);
        // Длинная цепочка не роняет стек.
        let long: Vec<Key> = (0..50_000).collect();
        assert_eq!(ordered(&long, |k| k.checked_sub(1), &mut Default::default()), long);
    }
    #[test]
    fn branches_are_moved_and_neighbours_follow() {
        let (_t, mut s) = setup();
        let act = s.create(*b"AACT", "ActionTest").unwrap();
        let root = s.sprout(*b"IDLE", "Root", Some(act), None).unwrap();
        let [a, b, c] = ["A", "B", "C"].map(|n| { let last = s.grove(*b"IDLE").of(Some(root)).last().copied(); s.sprout(*b"IDLE", n, Some(root), last).unwrap() });
        let line = |s: &Session, up: Key| s.grove(*b"IDLE").of(Some(up)).to_vec();
        let tidy = |s: &Session| assert!(s.grove(*b"IDLE").odd.is_empty(), "{:?}", s.grove(*b"IDLE").odd);
        assert_eq!((line(&s, act), line(&s, root)), (vec![root], vec![a, b, c]));
        assert_eq!(s.int_at(a, LOOSE), Some(0));
        let lone = s.sprout(*b"IDLE", "Lone", None, None).unwrap();
        assert_eq!(s.int_at(lone, LOOSE), Some(1));
        s.graft(lone, Some(act), Some(root)).unwrap();
        assert_eq!(s.int_at(lone, LOOSE), Some(0));
        s.undo();
        s.undo();
        let was = s.undo_label().map(String::from);
        // Последнюю — первой: у прежней первой появилась предыдущая.
        s.graft(c, Some(root), None).unwrap();
        assert_eq!((line(&s, root), s.grove(*b"IDLE").kin[&a].1), (vec![c, a, b], Some(c)));
        tidy(&s);
        // В ветвь соседа и обратно на прежнее место одной отменой.
        s.graft(a, Some(b), None).unwrap();
        assert_eq!((line(&s, root), line(&s, b)), (vec![c, b], vec![a]));
        assert!(s.graft(root, Some(a), None).is_err() && s.graft(b, Some(b), None).is_err() && s.graft(a, Some(root), Some(a)).is_err());
        assert!(s.graft(a, Some(root), Some(root)).is_err(), "соседа там нет");
        s.undo();
        s.undo();
        assert_eq!((line(&s, root), s.undo_label().map(String::from)), (vec![a, b, c], was));
        // Нового между двумя.
        let m = s.sprout(*b"IDLE", "Mid", Some(root), Some(a)).unwrap();
        assert_eq!(line(&s, root), [a, m, b, c]);
        // Удаление обычной командой не рвёт цепочку, даже если уходят двое подряд.
        s.remove(&[m, b]).unwrap();
        assert_eq!((line(&s, root), s.grove(*b"IDLE").kin[&c].1), (vec![a, c], Some(a)));
        tidy(&s);
        assert_eq!(s.grove(*b"IDLE").trail(c), [root, act]);
        assert_eq!(s.grove(*b"IDLE").beside(c), [Some(a), None]);
    }
    #[test]
    fn camera_paths_have_no_actions_above_them() {
        let (_t, mut s) = setup();
        let act = s.create(*b"AACT", "ActionTest").unwrap();
        assert!(s.sprout(*b"CPTH", "Bad", Some(act), Some(act)).is_err());
        let a = s.sprout(*b"CPTH", "One", None, None).unwrap();
        let b = s.sprout(*b"CPTH", "Two", Some(a), None).unwrap();
        assert!(s.graft(b, Some(act), None).is_err());
        s.graft(b, None, Some(a)).unwrap();
        assert_eq!(s.grove(*b"CPTH").of(None), [a, b]);
        assert!(s.graft(act, None, None).is_err());
    }
    #[test]
    fn story_nodes_keep_their_order_when_moved_and_removed() {
        let (_t, mut s) = setup();
        let [ev, other] = ["Event", "Other"].map(|n| s.create(*b"SMEN", n).unwrap());
        let branch = s.new_story_node(*b"SMBN", "Branch", ev).unwrap();
        let [a, b, c] = ["A", "B", "C"].map(|n| s.new_story_node(*b"SMQN", n, branch).unwrap());
        let line = |s: &Session, up: Key| s.grove(*b"SMQN").of(Some(up)).to_vec();
        assert_eq!((line(&s, ev), line(&s, branch)), (vec![branch], vec![a, b, c]));
        // Порядок решает, какой квест запустится первым.
        s.graft(c, Some(branch), None).unwrap();
        assert_eq!((line(&s, branch), s.form_of(a, "PreviousNode"), s.form_of(c, "PreviousNode")), (vec![c, a, b], Some(c), None));
        // Ветка переезжает вместе с узлами в другое событие, узел квестов внутрь другого не ложится.
        s.graft(branch, Some(other), None).unwrap();
        assert_eq!((line(&s, ev), line(&s, other), line(&s, branch).len()), (vec![], vec![branch], 3));
        assert!(s.graft(a, Some(b), None).is_err() && s.graft(a, None, None).is_err() && s.graft(ev, Some(other), None).is_err() && s.graft(branch, Some(a), None).is_err());
        assert!(s.sprout(*b"SMEN", "NewEvent", None, None).is_err() && s.sprout(*b"SMQN", "Lost", None, None).is_err());
        s.remove(&[a]).unwrap();
        assert_eq!((line(&s, branch), s.form_of(b, "PreviousNode")), (vec![c, b], Some(c)));
        assert!(s.grove(*b"SMEN").odd.is_empty());
    }
}
