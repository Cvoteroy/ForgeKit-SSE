//! Слои объектов: спрятать или запереть сразу целую группу. Это удобство редактора, а не данные игры: слои лежат
//! в папке настроек, в плагин ничего не пишется.
use super::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layer {
    pub name: String,
    pub hidden: bool,
    /// Мышь объекты этого слоя не замечает.
    pub locked: bool,
    /// Цвет рамок вокруг объектов слоя; без него рамок нет.
    pub color: Option<[u8; 3]>,
    /// Слой, внутри которого лежит этот: он прячет и запирает и его.
    pub parent: Option<usize>,
}
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Layers {
    pub list: Vec<Layer>,
    of: FxHashMap<Key, usize>,
    /// Сюда попадает всё новое.
    pub current: Option<usize>,
    /// Кого больше нет среди загруженных плагинов: запоминаем, чтобы не потерять.
    lost: Vec<(usize, String)>,
    hidden: Arc<FxHashSet<Key>>,
    locked: Arc<FxHashSet<Key>>,
    /// Какие смены номеров уже учтены.
    names: Arc<FxHashMap<Key, Key>>,
}
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Saved {
    name: String,
    hidden: bool,
    locked: bool,
    color: Option<[u8; 3]>,
    parent: Option<usize>,
    current: bool,
    items: Vec<String>,
}
impl Layers {
    pub fn of(&self, k: Key) -> Option<usize> {
        self.of.get(&k).copied()
    }
    pub fn members(&self, layer: usize) -> Vec<Key> {
        let mut v: Vec<Key> = self.of.iter().filter(|x| *x.1 == layer).map(|x| *x.0).collect();
        v.sort_unstable();
        v
    }
    /// Объекты спрятанных слоёв.
    pub fn hidden(&self) -> &Arc<FxHashSet<Key>> {
        &self.hidden
    }
    pub fn locked(&self, k: Key) -> bool {
        self.locked.contains(&k)
    }
    /// Положить в слой; `None` — вынуть из всех.
    pub fn put(&mut self, keys: &[Key], layer: Option<usize>) {
        for k in keys {
            match layer.filter(|l| *l < self.list.len()) { Some(l) => drop(self.of.insert(*k, l)), None => drop(self.of.remove(k)) }
        }
        self.settle();
    }
    /// Новый объект — в текущий слой, если он выбран.
    pub fn add_new(&mut self, keys: &[Key]) {
        if self.current.is_some() { self.put(keys, self.current) }
    }
    /// Слой и все, внутри которых он лежит. В испорченном файле бывает круг: дальше числа слоёв не идём.
    fn chain(&self, layer: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(layer).filter(|l| *l < self.list.len()), |l| self.list[*l].parent.filter(|p| *p < self.list.len())).take(self.list.len())
    }
    /// Можно ли положить слой внутрь другого: не в себя и не в свой же вложенный.
    pub fn fits(&self, layer: usize, parent: usize) -> bool {
        !self.chain(parent).any(|l| l == layer)
    }
    /// Слои в порядке дерева и глубина каждого.
    pub fn tree(&self) -> Vec<(usize, usize)> {
        let mut out = vec![];
        fn go(l: &Layers, up: Option<usize>, deep: usize, out: &mut Vec<(usize, usize)>) {
            for i in 0..l.list.len() { if l.list[i].parent == up && !out.iter().any(|x| x.0 == i) { out.push((i, deep)); go(l, Some(i), deep + 1, out) } }
        }
        go(self, None, 0, &mut out);
        for i in 0..self.list.len() { if !out.iter().any(|x| x.0 == i) { out.push((i, 0)) } }
        out
    }
    /// Цвет объекта: своего слоя или ближайшего из внешних.
    pub fn color(&self, k: Key) -> Option<[u8; 3]> {
        self.chain(self.of(k)?).find_map(|l| self.list[l].color)
    }
    /// Убрать слой; его объекты остаются без слоя.
    pub fn remove(&mut self, layer: usize) {
        let up = self.list.remove(layer).parent;
        self.of.retain(|_, l| *l != layer);
        self.lost.retain(|x| x.0 != layer);
        let down = |l: &mut usize| if *l > layer { *l -= 1 };
        // Вложенные поднимаются на его место.
        for x in &mut self.list {
            if x.parent == Some(layer) { x.parent = up }
            x.parent.iter_mut().for_each(down);
        }
        self.of.values_mut().for_each(down);
        self.lost.iter_mut().for_each(|x| down(&mut x.0));
        self.current = self.current.filter(|c| *c != layer).map(|mut c| { down(&mut c); c });
        self.settle();
    }
    /// Пересчитать спрятанное и запертое. Зовётся после любой перемены.
    pub fn settle(&mut self) {
        let set = |f: fn(&Layer) -> bool| {
            let on: Vec<bool> = (0..self.list.len()).map(|i| self.chain(i).any(|l| f(&self.list[l]))).collect();
            Arc::new(self.of.iter().filter(|x| on.get(*x.1) == Some(&true)).map(|x| *x.0).collect())
        };
        (self.hidden, self.locked) = (set(|l| l.hidden), set(|l| l.locked));
    }
    /// Записям сменили номера (или отменили это): объекты остаются в своих слоях.
    fn follow(&mut self, now: &Arc<FxHashMap<Key, Key>>) -> bool {
        if Arc::ptr_eq(&self.names, now) || self.names == *now { return false }
        let back: FxHashMap<Key, Key> = self.names.iter().map(|x| (*x.1, *x.0)).collect();
        self.of = self.of.iter().map(|(k, l)| { let first = back.get(k).unwrap_or(k); (*now.get(first).unwrap_or(first), *l) }).collect();
        self.names = now.clone();
        self.settle();
        true
    }
    fn file(dir: &Path, plugin: &str) -> PathBuf {
        dir.join("layers").join(format!("{plugin}.ron"))
    }
    /// У каждого активного плагина свой набор слоёв.
    pub fn load(dir: &Path, s: &Session) -> Layers {
        let v: Vec<Saved> = std::fs::read_to_string(Layers::file(dir, s.active_name())).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
        let mut l = Layers::default();
        for (i, x) in v.into_iter().enumerate() {
            l.list.push(Layer { name: x.name, hidden: x.hidden, locked: x.locked, color: x.color, parent: x.parent });
            if x.current { l.current = Some(i) }
            for t in x.items { match s.from_stable(&t) { Some(k) => drop(l.of.insert(k, i)), None => l.lost.push((i, t)) } }
        }
        l.names = s.renames().clone();
        l.settle();
        l
    }
    pub fn save(&self, dir: &Path, s: &Session) -> anyhow::Result<()> {
        let v: Vec<Saved> = self.list.iter().enumerate().map(|(i, l)| Saved {
            name: l.name.clone(), hidden: l.hidden, locked: l.locked, color: l.color, parent: l.parent, current: self.current == Some(i),
            items: self.members(i).iter().map(|k| s.stable(*k)).chain(self.lost.iter().filter(|x| x.0 == i).map(|x| x.1.clone())).collect(),
        }).collect();
        let f = Layers::file(dir, s.active_name());
        std::fs::create_dir_all(f.parent().unwrap())?;
        fk_core::plugin::write_atomic(&f, ron::ser::to_string_pretty(&v, Default::default())?.as_bytes())
    }
}

/// Цвета новым слоям по очереди: хорошо различимы на траве, камне и снегу.
const INKS: [[u8; 3]; 6] = [[255, 90, 80], [70, 170, 255], [255, 200, 40], [90, 220, 110], [210, 110, 255], [255, 140, 30]];
/// Чего хотят от слоя кнопки его строки.
enum Wish { Pick(usize), Put(Option<usize>), Remove(usize), Into(usize, Option<usize>) }

impl Editor {
    /// Слои активного плагина читаются при первом показе окна мира.
    pub(super) fn keep_layers(&mut self) {
        let name = self.s.active_name().to_string();
        if self.world.layers_of.as_ref() != Some(&name) {
            // Плагин сохранили под другим именем: слои те же.
            if self.world.layers_of.is_none() { self.world.layers = Layers::load(&env::config_dir(), &self.s) }
            self.world.layers_of = Some(name);
        }
        if self.world.layers.follow(self.s.renames()) { self.save_layers() }
    }
    fn save_layers(&mut self) {
        if let Err(e) = self.world.layers.save(&env::config_dir(), &self.s) { self.say(tf!("Слои действуют, но не записались: {e}"), true) }
    }
    /// Новые объекты идут в текущий слой.
    pub(super) fn into_layer(&mut self, keys: &[Key]) {
        if self.world.layers.current.is_some() {
            self.world.layers.add_new(keys);
            self.save_layers();
        }
    }
    pub(super) fn layers_window(&mut self, ctx: &egui::Context) {
        if !self.world.layers_open { return }
        let picked = self.world.picked.clone();
        let l = &mut self.world.layers;
        let (was, mut open, mut wish) = (l.clone(), true, None);
        crate::windows::window(ctx, t!("Слои"), egui::Id::unique("layers"), &mut open).collapsible(false).default_width(600.0).default_pos(ctx.content_rect().center() - egui::vec2(215.0, 250.0)).show(ctx, |ui| {
            ui.weak(t!("Слои видны только в редакторе и в плагин не пишутся. Отмеченный слой получает новые объекты"));
            egui::Grid::new("layers").num_columns(9).striped(true).show(ui, |ui| {
                if named(ui.radio(l.current.is_none(), ""), t!("Новое — без слоя")).clicked() { l.current = None }
                ui.label("");
                ui.label("");
                ui.label(t!("без слоя"));
                ui.label("");
                ui.label("");
                ui.label("");
                ui.label("");
                if ui.add_enabled(picked.iter().any(|k| l.of(*k).is_some()), egui::Button::new(t!("Сюда выбранное")).small()).clicked() { wish = Some(Wish::Put(None)) }
                ui.end_row();
                for (i, deep) in l.tree() {
                    let n = l.of.values().filter(|x| **x == i).count();
                    let title = l.list[i].name.clone();
                    if named(ui.radio(l.current == Some(i), ""), &tf!("Новое — в слой «{title}»")).clicked() { l.current = Some(i) }
                    let mut shown = !l.list[i].hidden;
                    if named(ui.checkbox(&mut shown, t!("виден")), &tf!("Виден: {title}")).changed() { l.list[i].hidden = !shown }
                    named(ui.checkbox(&mut l.list[i].locked, t!("заперт")), &tf!("Заперт: {title}")).on_hover_text(t!("Мышь не выбирает объекты этого слоя"));
                    ui.horizontal(|ui| {
                        if deep > 0 { ui.add_space(deep as f32 * 14.0); ui.weak("└"); }
                        // В таблице поле сжалось бы до прежней ширины столбца: ширину держим сами.
                        let h = ui.spacing().interact_size.y;
                        named(ui.add_sized([150.0, h], egui::TextEdit::singleline(&mut l.list[i].name)), &tf!("Имя слоя {}", i + 1));
                    });
                    ui.horizontal(|ui| {
                        let mut on = l.list[i].color.is_some();
                        if named(ui.checkbox(&mut on, ""), &tf!("Рамки цвета слоя «{title}»")).on_hover_text(t!("Обвести объекты слоя его цветом. Рамки видны, пока открыто это окно")).changed() { l.list[i].color = on.then(|| INKS[i % INKS.len()]) }
                        if let Some(c) = &mut l.list[i].color { named(ui.color_edit_button_srgb(c), &tf!("Цвет слоя «{title}»")); }
                    });
                    let up = l.list[i].parent;
                    let r = ui.menu_button(up.and_then(|p| l.list.get(p)).map_or(t!("внутрь…").to_string(), |p| tf!("в «{}»", p.name)), |ui| {
                        if ui.selectable_label(up.is_none(), t!("Сам по себе")).clicked() { wish = Some(Wish::Into(i, None)) }
                        for p in 0..l.list.len() { if l.fits(i, p) && ui.selectable_label(up == Some(p), &l.list[p].name).clicked() { wish = Some(Wish::Into(i, Some(p))) } }
                    }).response;
                    named(r, &tf!("Куда вложен слой «{title}»")).on_hover_text(t!("Вложенный слой прячется и запирается вместе с внешним"));
                    if named(ui.add_enabled(n > 0, egui::Button::new(n.to_string()).small()), &tf!("Выбрать слой «{title}»")).on_hover_text(t!("Выбрать объекты слоя в открытой ячейке")).clicked() { wish = Some(Wish::Pick(i)) }
                    if named(ui.small_button("✕"), &tf!("Убрать слой «{title}»")).on_hover_text(t!("Убрать слой. Объекты останутся")).clicked() { wish = Some(Wish::Remove(i)) }
                    if named(ui.add_enabled(!picked.is_empty(), egui::Button::new(t!("Сюда выбранное")).small()), &tf!("Выбранное — в слой «{title}»")).clicked() { wish = Some(Wish::Put(Some(i))) }
                    ui.end_row();
                }
            });
            if ui.button(t!("Новый слой")).clicked() {
                let name = (l.list.len() + 1..).map(|i| tf!("Слой {i}")).find(|n| l.list.iter().all(|x| x.name != *n)).unwrap();
                l.list.push(Layer { name, ..Default::default() });
            }
        });
        match wish {
            Some(Wish::Pick(i)) => {
                let v = l.members(i);
                if let Some(s) = &self.world.stage { self.world.picked = v.into_iter().filter(|k| s.thing(*k).is_some()).collect() }
            }
            Some(Wish::Put(to)) => l.put(&picked, to),
            Some(Wish::Remove(i)) => l.remove(i),
            Some(Wish::Into(i, to)) => l.list[i].parent = to.filter(|p| l.fits(i, *p)),
            None => {}
        }
        let l = &mut self.world.layers;
        l.settle();
        if *l != was {
            let gone: Vec<Key> = self.world.picked.iter().copied().filter(|k| self.world.layers.hidden().contains(k)).collect();
            self.world.picked.retain(|k| !gone.contains(k));
            self.save_layers();
        }
        self.world.layers_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removing_a_layer_keeps_the_rest_in_place() {
        let mut l = Layers { list: ["a", "b", "c"].map(|n| Layer { name: n.into(), ..Default::default() }).to_vec(), ..Default::default() };
        l.put(&[1], Some(0));
        l.put(&[2, 3], Some(1));
        l.put(&[4], Some(2));
        l.lost = vec![(1, "Gone.esp|000001".into()), (2, "Gone.esp|000002".into())];
        l.current = Some(2);
        l.list[2].hidden = true;
        l.settle();
        assert_eq!(l.hidden().len(), 1);
        l.remove(1);
        assert_eq!((l.members(0), l.members(1), l.of(2), l.current), (vec![1], vec![4], None, Some(1)));
        assert_eq!(l.lost, [(1, "Gone.esp|000002".to_string())]);
        assert!(l.hidden().contains(&4));
        l.add_new(&[9]);
        assert_eq!(l.of(9), Some(1));
        l.put(&[4], Some(7));
        assert_eq!(l.of(4), None, "слоя с таким номером нет");
    }
    /// Номер записи сменили, вернули и сменили снова: объект всё время в своём слое.
    #[test]
    fn a_new_number_does_not_lose_the_layer() {
        let mut l = Layers { list: vec![Layer { name: "дом".into(), hidden: true, ..Default::default() }], ..Default::default() };
        l.put(&[10, 11], Some(0));
        let names = |v: &[(Key, Key)]| Arc::new(v.iter().copied().collect::<FxHashMap<_, _>>());
        assert!(!l.follow(&names(&[])));
        for (now, want) in [(names(&[(10, 20)]), vec![11, 20]), (names(&[(10, 30), (11, 21)]), vec![21, 30]), (names(&[]), vec![10, 11]), (names(&[(11, 12)]), vec![10, 12])] {
            assert!(l.follow(&now) && !l.follow(&now));
            assert!(l.members(0) == want && want.iter().all(|k| l.hidden().contains(k)), "{:?}", l.members(0));
        }
    }
    /// Внешний слой прячет вложенные, отдаёт им цвет; в круг слои не сложить; убранный слой отдаёт вложенные своему внешнему.
    #[test]
    fn layers_lie_inside_each_other() {
        let mut l = Layers { list: ["дом", "кухня", "полка", "улица"].map(|n| Layer { name: n.into(), ..Default::default() }).to_vec(), ..Default::default() };
        (l.list[1].parent, l.list[2].parent) = (Some(0), Some(1));
        l.put(&[10], Some(0));
        l.put(&[20], Some(2));
        l.put(&[30], Some(3));
        l.list[0].hidden = true;
        l.list[0].color = Some([1, 2, 3]);
        l.list[1].locked = true;
        l.settle();
        assert!(l.hidden().contains(&10) && l.hidden().contains(&20) && !l.hidden().contains(&30));
        assert!(l.locked(20) && !l.locked(10));
        assert_eq!((l.color(20), l.color(30)), (Some([1, 2, 3]), None));
        assert_eq!(l.tree(), [(0, 0), (1, 1), (2, 2), (3, 0)]);
        assert!(!l.fits(0, 2) && !l.fits(1, 1) && l.fits(3, 2));
        l.remove(1);
        assert_eq!((l.list[1].name.as_str(), l.list[1].parent, l.tree()), ("полка", Some(0), vec![(0, 0), (1, 1), (2, 0)]));
        // Круг из испорченного файла не вешает программу, и слои из него не теряются.
        (l.list[0].parent, l.list[1].parent) = (Some(1), Some(0));
        l.settle();
        assert_eq!(l.tree().len(), 3);
    }
}
