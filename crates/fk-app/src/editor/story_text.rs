//! Разговор текстом: лист сценария в полях узла «Разговор». Enter — следующая строка, Tab — вариант ответа.
use super::*;
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{Color32, FontId, Stroke};
use fk_core::deeds::Shelf;
use fk_core::script_text::{first_arrow, moods, parse, row, speaker_in, Ask, Fault, Next, Row, Talk};

const STEP: usize = 4;

pub struct Sheet {
    pub quest: Key,
    pub root: Key,
    talk: Talk,
    pub text: String,
    faults: Vec<Fault>,
    /// Для какого текста найдены ошибки.
    checked: Option<(String, u64)>,
    paint: (String, LayoutJob),
    pub focus: bool,
    /// Для какой ревизии записей и имён стадий прочитан разговор.
    pub last: Option<(u64, u64)>,
    walk: Option<Walk>,
    hint: Option<Hint>,
}
impl Sheet {
    pub fn dirty(&self) -> bool {
        self.last.is_some() && self.text != self.talk.text
    }
}
/// Прохождение: где стоим и что уже сказано.
#[derive(Clone, Default)]
struct Walk {
    at: Option<(usize, usize)>,
    log: Vec<(bool, String)>,
    over: Option<String>,
}
/// Подсказка по «@»: начало слова в знаках, само слово и найденное.
struct Hint {
    from: usize,
    word: String,
    list: Vec<(String, String)>,
    cur: usize,
}

// ───── правка листа: чистые функции, место — номер знака ─────

fn byte(t: &str, n: usize) -> usize {
    t.char_indices().nth(n).map_or(t.len(), |x| x.0)
}
fn chars(t: &str, b: usize) -> usize {
    t[..b].chars().count()
}
/// Начало и конец строки, где стоит курсор, в байтах.
fn span(t: &str, cur: usize) -> (usize, usize) {
    let b = byte(t, cur);
    (t[..b].rfind('\n').map_or(0, |i| i + 1), t[b..].find('\n').map_or(t.len(), |i| b + i))
}
fn lead(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}
/// Кто говорил последним выше этого места.
fn above(t: &str, b: usize) -> Option<String> {
    t[..b].lines().rev().find_map(speaker_in)
}
fn is_blank_say(l: &str) -> bool {
    let l = l.trim();
    l.is_empty() || l == "*" || l.ends_with(':') && row(l) == Row::Say && speaker_in(l).is_some()
}
/// Enter: под фразой игрока — ответ NPC, под ответом — ещё ответ, на пустой строке — вариант игрока.
fn on_enter(t: &mut String, cur: usize, who: Option<&str>) -> usize {
    let (a, z) = span(t, cur);
    let b = byte(t, cur);
    let line = t[a..z].to_string();
    let (pad, kind) = (lead(&line), row(&line));
    if kind == Row::Say && b == z && is_blank_say(&line) {
        let new = format!("{}> ", " ".repeat(pad));
        t.replace_range(a..z, &new);
        return chars(t, a + new.len());
    }
    // Пустой вариант — это «хватит вариантов»: ступенью левее.
    if kind == Row::Ask && line.trim() == ">" && pad >= STEP {
        let new = format!("{}> ", " ".repeat(pad - STEP));
        t.replace_range(a..z, &new);
        return chars(t, a + new.len());
    }
    let who = above(t, z).or_else(|| who.map(String::from));
    let name = who.map_or(String::new(), |w| format!("{w}: "));
    // Внутри слов Enter делит строку, а стрелки остаются на прежней.
    let rest = if b < z && first_arrow(&t[a..z]).is_none_or(|x| a + x > b) { let end = first_arrow(&t[a..z]).map_or(z, |x| a + x); let r = t[b..end].trim().to_string(); t.replace_range(b..end, if end < z { "  " } else { "" }); r } else { String::new() };
    let z = t[a..].find('\n').map_or(t.len(), |i| a + i);
    let new = match kind { Row::Ask => format!("\n{}{name}", " ".repeat(pad + STEP)), Row::Say => format!("\n{}{name}", " ".repeat(pad)), _ => format!("\n{}", " ".repeat(pad)) };
    t.insert_str(z, &format!("{new}{rest}"));
    chars(t, z + new.len())
}
/// Tab: пустая строка ответа становится вариантом игрока, остальное уходит на ступень вправо вместе с тем, что под ним.
fn on_tab(t: &mut String, cur: usize, back: bool) -> usize {
    let (a, z) = span(t, cur);
    let line = t[a..z].to_string();
    let pad = lead(&line);
    if !back && row(&line) != Row::Ask && is_blank_say(&line) {
        let new = format!("{}> ", " ".repeat(pad));
        t.replace_range(a..z, &new);
        return chars(t, a + new.len());
    }
    // Вложенное едет следом за своей фразой.
    let mut end = z;
    if row(&line) == Row::Ask {
        while end < t.len() {
            let e = t[end + 1..].find('\n').map_or(t.len(), |i| end + 1 + i);
            let l = &t[end + 1..e];
            if !l.trim().is_empty() && lead(l) <= pad { break }
            end = e;
        }
    }
    let new: Vec<String> = t[a..end].split('\n').map(|l| if back { l[lead(l).min(STEP)..].to_string() } else if l.trim().is_empty() { l.into() } else { format!("{}{l}", " ".repeat(STEP)) }).collect();
    t.replace_range(a..end, &new.join("\n"));
    let first = new[0].len() as isize - (z - a) as isize;
    (cur as isize + first).max(chars(t, a) as isize) as usize
}
#[derive(Clone, Copy, PartialEq)]
enum Add {
    Ask,
    Say,
    Star,
}
/// Новая строка под текущей.
fn add_row(t: &mut String, cur: usize, what: Add, who: Option<&str>) -> usize {
    let (a, z) = span(t, cur);
    let line = t[a..z].to_string();
    let (pad, kind) = (lead(&line), row(&line));
    let name = above(t, z).or_else(|| who.map(String::from)).map_or(String::new(), |w| format!("{w}: "));
    let deep = match (kind, what) { (Row::Ask, Add::Say | Add::Star) => pad + STEP, _ => pad };
    let body = match what { Add::Ask => "> ".to_string(), Add::Say => name, Add::Star => format!("* {name}") };
    let empty = line.trim().is_empty();
    let new = format!("{}{}{body}", if empty { "" } else { "\n" }, " ".repeat(deep));
    if empty { t.replace_range(a..z, &new); return chars(t, a + new.len()) }
    t.insert_str(z, &new);
    chars(t, z + new.len())
}
/// Пометка в начало ответа. Второе условие дописывается к первому.
fn add_tag(t: &mut String, cur: usize, tag: &str) -> usize {
    let (mut a, mut z) = span(t, cur);
    if row(&t[a..z]) == Row::Ask {
        // Условие принадлежит ответу: берём первый под фразой, а если его нет — заводим молчаливый.
        let pad = lead(&t[a..z]);
        let next = (z < t.len()).then(|| { let e = t[z + 1..].find('\n').map_or(t.len(), |i| z + 1 + i); (z + 1, e) }).filter(|(x, y)| lead(&t[*x..*y]) > pad && row(&t[*x..*y]) == Row::Say);
        match next { Some(n) => (a, z) = n, None => { let new = format!("\n{}", " ".repeat(pad + STEP)); t.insert_str(z, &new); (a, z) = (z + 1, z + new.len()) } }
    }
    let line = &t[a..z];
    let word = t!("если ");
    if let (Some(c), Some(i)) = (tag.strip_prefix(word), line.find(&format!("[{word}"))) {
        let mut deep = 0;
        if let Some(e) = line[i..].char_indices().find(|(_, c)| { match c { '[' => deep += 1, ']' => deep -= 1, _ => {} } deep == 0 }) {
            let at = a + i + e.0;
            let new = format!(" {} {c}", t!("и"));
            t.insert_str(at, &new);
            return chars(t, at + new.len());
        }
    }
    let l = line.trim_start();
    let at = a + lead(line) + if l.starts_with('*') { l.len() - l[1..].trim_start().len() } else { 0 };
    let new = format!("[{tag}] ");
    t.insert_str(at, &new);
    chars(t, at + new.len() - 2)
}
fn add_go(t: &mut String, cur: usize, to: &str) -> usize {
    let (_, z) = span(t, cur);
    let new = format!("  → {to}");
    t.insert_str(z, &new);
    chars(t, z + new.len())
}
/// Настроение после имени; пустое — убрать.
fn set_mood(t: &mut String, cur: usize, mood: &str) -> usize {
    let (a, z) = span(t, cur);
    let line = t[a..z].to_string();
    let (Some(who), Some(colon)) = (speaker_in(&line), line.find(':')) else { return cur };
    let Some(at) = line.find(&who) else { return cur };
    let new = if mood.is_empty() { who } else { format!("{who} ({mood})") };
    t.replace_range(a + at..a + colon, &new);
    chars(t, a + at + new.len())
}

/// Раскраска. Длинная строка переносится под своё начало, а не к левому краю.
fn paint(t: &str, bad: &[Fault], wide: f32, glyph: f32) -> LayoutJob {
    let (plain, mark, ask, tag, name, go, dim) = (Color32::from_gray(222), Color32::from_rgb(110, 165, 225), Color32::from_rgb(150, 195, 245), Color32::from_rgb(214, 180, 110), Color32::from_rgb(100, 205, 180), Color32::from_rgb(140, 205, 120), Color32::from_gray(130));
    let mut job = LayoutJob { text: t.to_string(), ..Default::default() };
    job.wrap.max_width = wide;
    let pad = std::cell::Cell::new(0.0f32);
    let mut push = |a: usize, b: usize, c: Color32, wrong: bool| if a < b {
        let mut f = TextFormat::simple(FontId::monospace(13.0), c);
        if wrong { f.underline = Stroke::new(1.5, ERR) }
        job.sections.push(egui::text::LayoutSection { leading_space: 0.0, wrap_indent: pad.get(), byte_range: a.into()..b.into(), format: f });
    };
    let mut at = 0;
    for (n, l) in t.split_inclusive('\n').enumerate() {
        let wrong = bad.iter().any(|f| f.line == n);
        let (a, z) = (at, at + l.len());
        at = z;
        let body = l.trim_end_matches('\n');
        let head = a + body.len() - body.trim_start().len();
        // На узком листе отступ не должен съесть всю строку.
        pad.set((((head - a) + 2) as f32 * glyph).min(wide * 0.5));
        push(a, head, plain, false);
        let end = first_arrow(body).map_or(a + body.len(), |x| a + x);
        match row(body) {
            Row::Blank => {}
            Row::Go => {}
            Row::Ask => {
                push(head, (head + 1).min(end), mark, wrong);
                let label = t[head..end].rfind(" #").map_or(end, |x| head + x);
                push((head + 1).min(end), label, ask, wrong);
                push(label, end, dim, wrong);
            }
            Row::Say => {
                let mut i = head;
                if t[i..end].starts_with('*') { push(i, i + 1, mark, wrong); i += 1 }
                loop {
                    let skip = t[i..end].len() - t[i..end].trim_start().len();
                    if !t[i + skip..end].starts_with('[') { break }
                    let mut deep = 0;
                    let e = t[i + skip..end].char_indices().find(|(_, c)| { match c { '[' => deep += 1, ']' => deep -= 1, _ => {} } deep == 0 }).map_or(end, |x| i + skip + x.0 + 1);
                    push(i, e, tag, wrong);
                    i = e;
                    if i >= end { break }
                }
                let c = speaker_in(&t[head..end]).and_then(|_| t[i..end].find(':')).map_or(i, |x| i + x + 1);
                push(i, c, name, wrong);
                push(c, end, plain, wrong);
            }
        }
        push(end.max(head), a + body.len(), go, wrong);
        push(a + body.len(), z, plain, false);
    }
    job
}

impl Editor {
    /// Прочитать лист заново, если записи с тех пор изменились. Набранное, но не записанное остаётся.
    fn read_talk(&mut self, q: Key, root: Key) {
        let now = (self.s.revision, self.qw.plot.named_at());
        if self.qw.plot.talk.as_ref().is_some_and(|t| (t.quest, t.root, t.last) == (q, root, Some(now))) { return }
        let names = self.stage_titles(q);
        let talk = self.reading(|s, x: &Shelf| s.talk_text(q, root, &names, x));
        match &mut self.qw.plot.talk {
            Some(t) if (t.quest, t.root) == (q, root) => {
                if !t.dirty() { t.text = talk.text.clone() }
                (t.talk, t.last, t.checked) = (talk, Some(now), None);
            }
            x => {
                // Текст с ошибкой ждал здесь, пока смотрели другой узел.
                let text = self.qw.plot.drafts.remove(&root).unwrap_or_else(|| talk.text.clone());
                *x = Some(Sheet { quest: q, root, text, talk, faults: vec![], checked: None, paint: Default::default(), focus: false, last: Some(now), walk: None, hint: None });
            }
        }
    }
    fn check_talk(&mut self) {
        let Some(t) = &mut self.qw.plot.talk else { return };
        let key = (t.text.clone(), self.s.revision);
        if t.checked.as_ref() == Some(&key) { return }
        t.faults = if t.dirty() { self.s.check_talk(&t.talk, &t.text) } else { vec![] };
        t.checked = Some(key);
        t.paint.0 = "\0".into();
    }
    /// Записать набранный разговор. Вызывается, когда лист отпустили, сменили узел или сохраняют плагин.
    pub(super) fn flush_talk(&mut self) {
        if !self.qw.plot.talk.as_ref().is_some_and(|t| t.dirty()) { return }
        self.check_talk();
        let Some(t) = &self.qw.plot.talk else { return };
        let (q, root, old, text) = (t.quest, t.root, t.talk.clone(), t.text.clone());
        if let Some(f) = t.faults.first() {
            let m = tf!("Разговор не записан, строка {}: {}", f.line + 1, f.text);
            self.qw.plot.drafts.insert(root, text);
            return self.say(m, true);
        }
        let names = self.stage_titles(q);
        let r = self.woven(|s, x| s.set_talk(&old, &text, &names, x));
        if let Some(w) = self.done(r, |_| None) {
            self.name_stages(q, &w.stages);
            // Своё же имя стадии не считается чужой правкой: лист перечитается целиком.
            if let Some(t) = &mut self.qw.plot.talk { t.last = None }
        } else { self.qw.plot.drafts.insert(root, text); }
    }

    pub(super) fn talk_ui(&mut self, ui: &mut Ui, q: Key, root: Key) {
        self.read_talk(q, root);
        self.check_talk();
        let names = self.stage_titles(q);
        let who = self.s.talk_speaker(q, root).map(|w| match w { fk_core::asks::Who::Npc(k) => self.s.row(k).map_or(String::new(), |r| if r.name.is_empty() { r.edid.to_string() } else { r.name.to_string() }), fk_core::asks::Who::Alias(a) => self.s.role_title(q, a) });
        let id = egui::Id::unique(("talk sheet", root));
        let Some(mut t) = self.qw.plot.talk.take() else { return };
        let cur: usize = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map_or(t.text.chars().count(), |r| r.primary.index.into());
        let cur = cur.min(t.text.chars().count());
        let mut to: Option<usize> = None;
        let (mut save, mut tree) = (false, false);

        // Кнопки: всё то же можно набрать руками, но их видно.
        ui.horizontal_wrapped(|ui| {
            for (n, a, h) in [(t!("> Игрок"), Add::Ask, t!("Фраза, которую выбирает игрок")), (t!("Ответ"), Add::Say, t!("Ещё одна реплика того же NPC")), (t!("* Вариант"), Add::Star, t!("Другой ответ на ту же фразу. Игра берёт первый, у которого выполнены условия"))] {
                if ui.button(n).on_hover_text(h).clicked() { to = Some(add_row(&mut t.text, cur, a, who.as_deref())) }
            }
            ui.menu_button(t!("Условие"), |ui| {
                let mut put = |ui: &mut Ui, label: &str, c: String| if ui.button(label).clicked() { to = Some(add_tag(&mut t.text, cur, &tf!("если {c}"))); ui.close() };
                put(ui, t!("У игрока есть предмет"), t!("у игрока есть @").into());
                put(ui, t!("У игрока нет предмета"), t!("у игрока нет @").into());
                ui.menu_button(t!("Навык игрока"), |ui| for (_, s) in fk_core::schema::schema().enums.get("Skill").map(|e| e.items.as_slice()).unwrap_or_default().iter().filter(|x| x.0 >= 6) { put(ui, s, tf!("у игрока {s} ≥ 50")) });
                ui.menu_button(t!("Стадия пройдена"), |ui| { for (_, x) in &names { put(ui, x, tf!("пройдено «{x}»")) } if names.is_empty() { ui.weak(t!("у стадий ещё нет имён")); } });
                ui.menu_button(t!("Стадия не пройдена"), |ui| for (_, x) in &names { put(ui, x, tf!("не пройдено «{x}»")) });
                put(ui, t!("Игрок во фракции"), t!("игрок во фракции @").into());
                put(ui, t!("Случайно, один раз из трёх"), "GetRandomPercent() < 33".into());
                ui.separator();
                for (label, tag) in [(t!("Сказать один раз"), t!("один раз")), (t!("Случайный из вариантов"), t!("случайно"))] { if ui.button(label).clicked() { to = Some(add_tag(&mut t.text, cur, tag)); ui.close() } }
            });
            ui.menu_button(t!("Переход"), |ui| {
                let mut go = |ui: &mut Ui, label: &str, x: &str| if ui.button(label).clicked() { to = Some(add_go(&mut t.text, cur, x)); ui.close() };
                go(ui, t!("Назад к вариантам"), t!("назад"));
                go(ui, t!("Конец разговора"), t!("конец"));
                ui.separator();
                for (_, x) in &names { go(ui, x, x) }
                go(ui, t!("Новая стадия: допишите имя"), "");
            });
            ui.menu_button(t!("Настроение"), |ui| for (i, m) in moods().iter().enumerate() { if ui.button(*m).clicked() { to = Some(set_mood(&mut t.text, cur, if i == 0 { "" } else { m })); ui.close() } });
            let on = t.walk.is_some();
            if ui.selectable_label(on, t!("Пройти")).on_hover_text(t!("Выбирать ответы, как игрок")).clicked() { t.walk = if on { None } else { Some(Walk::default()) } }
            tree = ui.button(t!("Деревом")).on_hover_text(t!("Тот же разговор узлами: вкладка «Диалоги»")).clicked();
            if t.dirty() { save = ui.button(t!("Записать")).on_hover_text("Ctrl+Enter").clicked(); ui.colored_label(if t.faults.is_empty() { ACCENT } else { ERR }, "●").on_hover_text(t!("Есть незаписанное. Записывается само, когда вы уходите с листа")); }
        });

        // Строка под курсором: её запись, озвучка, условия.
        let line = t.text[..byte(&t.text, cur)].matches('\n').count();
        let bind = if t.dirty() { None } else { t.talk.binds.get(line).copied() };
        let info = bind.and_then(|b| b.info);
        egui::Panel::bottom("talk foot").resizable(false).show(ui, |ui| {
            for f in t.faults.iter().take(3) { if ui.add(egui::Label::new(RichText::new(tf!("строка {}: {}", f.line + 1, f.text)).color(ERR)).wrap().sense(egui::Sense::click())).clicked() { to = Some(t.text.split('\n').take(f.line + 1).map(|l| l.chars().count() + 1).sum::<usize>().saturating_sub(1)) } }
            ui.horizontal_wrapped(|ui| {
                ui.weak(tf!("строка {}", line + 1));
                if let Some(k) = info.or(bind.and_then(|b| b.topic)) { if ui.link(self.s.describe_nested(k)).on_hover_text(t!("Открыть запись: озвучка, анимации и всё, чего нет в тексте")).clicked() { self.open(k) } }
                if info.is_some_and(|k| t.talk.locked.contains(&k)) { ui.weak(t!("код без исходника")); }
                ui.weak(t!("Enter — дальше, Tab — вариант игрока, @ — подсказка по записям"));
            });
        });
        if t.walk.is_some() {
            let room = ui.available_height();
            egui::Panel::bottom("talk walk").resizable(true).default_size(room * 0.4).max_size(room * 0.8).show(ui, |ui| walk_ui(ui, &mut t));
        }

        // Клавиши раньше поля: иначе Enter и Tab сделали бы своё.
        let on = ui.memory(|m| m.has_focus(id));
        if on && !self.modal() {
            let hit = |m: Modifiers, k: K| ui.input_mut(|i| i.consume_key(m, k));
            if hit(Modifiers::COMMAND, K::Enter) { save = true }
            let mut took = false;
            if let Some(h) = t.hint.as_mut().filter(|h| !h.list.is_empty()) {
                let n = h.list.len();
                if hit(Modifiers::NONE, K::ArrowDown) { h.cur = (h.cur + 1) % n }
                if hit(Modifiers::NONE, K::ArrowUp) { h.cur = (h.cur + n - 1) % n }
                if hit(Modifiers::NONE, K::Escape) { h.list.clear(); ui.memory_mut(|m| m.request_focus(id)) }
                else if hit(Modifiers::NONE, K::Enter) || hit(Modifiers::NONE, K::Tab) { let i = h.cur; to = take(&mut t, i, cur); took = true }
            }
            if !took {
                if hit(Modifiers::SHIFT, K::Tab) { to = Some(on_tab(&mut t.text, cur, true)) }
                else if hit(Modifiers::NONE, K::Tab) { to = Some(on_tab(&mut t.text, cur, false)) }
                else if hit(Modifiers::NONE, K::Enter) { to = Some(on_enter(&mut t.text, cur, who.as_deref())) }
            }
        }
        if let Some(n) = to {
            let mut st = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(n))));
            st.store(ui.ctx(), id);
            t.focus = true;
        }
        let tall = ui.available_height();
        egui::ScrollArea::vertical().id_salt(("talk", root)).auto_shrink(false).show(ui, |ui| {
            let (cache, bad) = (&mut t.paint, &t.faults);
            let glyph = ui.fonts_mut(|f| f.glyph_width(&FontId::monospace(13.0), ' '));
            let mut lay = |ui: &Ui, b: &dyn egui::TextBuffer, wide: f32| {
                if cache.0 != b.as_str() || cache.1.text.is_empty() || cache.1.wrap.max_width != wide { *cache = (b.as_str().to_string(), paint(b.as_str(), bad, wide, glyph)) }
                ui.ctx().fonts_mut(|f| f.layout_job(cache.1.clone()))
            };
            // Пометка для Ctrl+Z: в этом поле отмена относится к тексту.
            ui.data_mut(|d| d.insert_temp(id, true));
            let o = egui::TextEdit::multiline(&mut t.text).id(id).code_editor().desired_width(f32::INFINITY).desired_rows(((tall - 12.0) / 15.0).max(6.0) as usize).layouter(&mut lay).show(ui);
            named(o.response.response.clone(), t!("Текст разговора"));
            if std::mem::take(&mut t.focus) { o.response.response.request_focus() }
            if o.response.response.changed() {
                // Стрелку с клавиатуры не набрать: два знака становятся одним, курсор едет следом.
                if let Some(i) = t.text.find("->").filter(|i| !t.text[..*i].ends_with('\\')) {
                    t.text.replace_range(i..i + 2, "→");
                    let now: usize = o.state.cursor.char_range().map_or(0, |r| r.primary.index.into());
                    if chars(&t.text, i) < now { let mut st = o.state.clone(); st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(now - 1)))); st.store(ui.ctx(), id) }
                }
            }
            if o.response.response.lost_focus() { save = true }
            self.talk_hint(ui, &mut t, id, &o);
        });
        self.qw.plot.talk = Some(t);
        if save { self.flush_talk() }
        if tree { self.flush_talk(); (self.qw.tab, self.qw.graph.focus) = (quest::QTab::Dialog, Some(root)); }
    }
    /// Записи по началу имени после «@»: предметы, NPC, фракции — всё, что бывает в условии.
    fn talk_hint(&mut self, ui: &mut Ui, t: &mut Sheet, id: egui::Id, o: &egui::text_edit::TextEditOutput) {
        let cur: Option<usize> = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.into());
        let Some(cur) = cur.filter(|_| ui.memory(|m| m.has_focus(id))) else { return t.hint = None };
        let b = byte(&t.text, cur);
        let tail = t.text[..b].rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or("");
        let start = b - tail.len();
        if !t.text[..start].ends_with('@') { return t.hint = None }
        let from = chars(&t.text, start - 1);
        if t.hint.as_ref().is_none_or(|h| h.word != tail || h.from != from) {
            let low = tail.to_lowercase();
            let mut v: Vec<(bool, usize, &fk_core::session::Row)> = self.s.rows.iter().filter(|r| r.alive && !r.edid.is_empty() && !matches!(&r.sig, b"CELL" | b"DIAL" | b"DLBR")).filter_map(|r| { let e = r.edid.to_lowercase(); e.contains(&low).then_some((!e.starts_with(&low), e.len(), r)) }).collect();
            // Своё нужнее чужого, начало имени — середины.
            v.sort_by_key(|x| (!x.2.active, x.0, x.1));
            t.hint = Some(Hint { from, word: tail.into(), list: v.into_iter().take(9).map(|x| (x.2.edid.to_string(), format!("{} {}", sig_str(x.2.sig), x.2.name))).collect(), cur: 0 });
        }
        let Some(h) = &t.hint else { return };
        if h.list.is_empty() { return }
        let r = o.galley.pos_from_cursor(CCursor::new(cur)).translate(o.galley_pos.to_vec2());
        let mut got = None;
        egui::Area::new(id.with("names")).order(egui::Order::Foreground).fixed_pos(r.left_bottom() + egui::vec2(0.0, 3.0)).constrain(true).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| for (i, (e, what)) in h.list.iter().enumerate() {
                if ui.add(egui::Button::selectable(i == h.cur, e).right_text(RichText::new(what).weak()).min_size([320.0, 18.0].into())).clicked() { got = Some(i) }
            });
        });
        if let Some(i) = got { if let Some(n) = take(t, i, cur) {
            let mut st = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(n))));
            st.store(ui.ctx(), id);
            t.focus = true;
        } }
    }
}
/// Поставить выбранное имя на место «@слова».
fn take(t: &mut Sheet, i: usize, cur: usize) -> Option<usize> {
    let h = t.hint.take()?;
    let name = &h.list.get(i)?.0;
    let (a, b) = (byte(&t.text, h.from), byte(&t.text, cur));
    if a >= b { return None }
    t.text.replace_range(a..b, name);
    Some(h.from + name.chars().count())
}

/// Что игрок может сказать сейчас: слова, условие и куда это ведёт.
fn choices(asks: &[Ask], at: Option<(usize, usize)>) -> Vec<(String, (usize, usize))> {
    let each = |a: usize| -> Vec<(String, (usize, usize))> {
        asks[a].replies.iter().enumerate().map(|(r, x)| {
            let words = if !x.prompt.is_empty() { x.prompt.clone() } else if asks[a].text.is_empty() { t!("(начало)").into() } else { asks[a].text.clone() };
            (if x.cond.is_empty() { words } else { tf!("{words}  [если {}]", x.cond) }, (a, r))
        }).collect()
    };
    let Some((a, r)) = at else { return if asks.is_empty() { vec![] } else { each(0) } };
    // «Назад» — варианты предыдущей фразы; круг из одних «назад» обрывается.
    let (mut a, mut r) = (a, r);
    for _ in 0..asks.len() + 1 {
        let next = &asks[a].replies[r].next;
        if next[..] == [Next::Back] { match asks[a].up { Some(u) => { (a, r) = u; continue } None => return vec![] } }
        return next.iter().flat_map(|n| match n {
            Next::Topic(i) => each(*i),
            Next::Label(l) => asks.iter().position(|x| x.label.as_ref().is_some_and(|y| y.eq_ignore_ascii_case(l))).map_or(vec![], each),
            Next::Back => vec![],
        }).collect();
    }
    vec![]
}
fn walk_ui(ui: &mut Ui, t: &mut Sheet) {
    let (asks, _) = parse(&t.text);
    let Some(w) = &mut t.walk else { return };
    // Лист правили: место, где стояли, могло исчезнуть.
    if w.at.is_some_and(|(a, r)| asks.get(a).is_none_or(|x| x.replies.len() <= r)) { *w = Walk::default() }
    let mut go = None;
    let all = if w.over.is_some() { vec![] } else { choices(&asks, w.at) };
    egui::Panel::bottom("walk choices").resizable(false).show(ui, |ui| {
        if let Some(x) = &w.over { ui.weak(x); }
        else if all.is_empty() { ui.weak(t!("Вариантов больше нет: игра вернётся к списку тем")); }
        egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| for (x, to) in &all { if ui.add(egui::Button::new(format!("> {x}")).wrap()).clicked() { go = Some((x.clone(), *to)) } });
        if !w.log.is_empty() && ui.button(t!("Сначала")).clicked() { *w = Walk::default() }
    });
    egui::ScrollArea::vertical().id_salt("walk log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| for (me, x) in &w.log {
        let c = if *me { Color32::from_rgb(150, 195, 245) } else { Color32::from_gray(222) };
        ui.add(egui::Label::new(RichText::new(x).color(c)).wrap());
    });
    if let Some((x, (a, r))) = go {
        let y = &asks[a].replies[r];
        w.log.push((true, format!("> {x}")));
        let who = y.who.clone().unwrap_or_default();
        for s in &y.says { w.log.push((false, format!("{who}: {}", s.text))) }
        for g in &y.goals { w.log.push((false, match g { fk_core::script_text::Goal::Stage(n) => tf!("→ стадия {n}"), fk_core::script_text::Goal::Named(n) => format!("→ {n}") })) }
        w.at = Some((a, r));
        if y.end { w.over = Some(t!("Разговор окончен").into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Знак «|» в примерах — курсор.
    fn case(f: impl Fn(&mut String, usize) -> usize, from: &str, to: &str) {
        let cur = from.chars().position(|c| c == '|').unwrap();
        let mut t = from.replace('|', "");
        let n = f(&mut t, cur);
        let mut out: Vec<char> = t.chars().collect();
        out.insert(n.min(out.len()), '|');
        assert_eq!(out.into_iter().collect::<String>(), to, "из «{from}»");
    }
    #[test]
    fn enter_and_tab_write_a_conversation() {
        let enter = |t: &mut String, c: usize| on_enter(t, c, Some("Хальдор"));
        case(enter, "> Привет|", "> Привет\n    Хальдор: |");
        case(enter, "> Привет\n    Кузнец: Да.|", "> Привет\n    Кузнец: Да.\n    Кузнец: |");
        case(enter, "> Привет\n    Кузнец: Да.\n    Кузнец: |", "> Привет\n    Кузнец: Да.\n    > |");
        case(enter, "> А\n    > |", "> А\n> |");
        case(enter, "> А\n    Кузнец: Раз.| Два.  → конец", "> А\n    Кузнец: Раз.  → конец\n    Кузнец: |Два.");
        let tab = |t: &mut String, c: usize| on_tab(t, c, false);
        let back = |t: &mut String, c: usize| on_tab(t, c, true);
        case(tab, "> А\n    Кузнец: |", "> А\n    > |");
        case(tab, "> А\n> Б|\n    К: да\n> В", "> А\n    > Б|\n        К: да\n> В");
        case(back, "> А\n    > Б|\n        К: да\n    > В", "> А\n> Б|\n    К: да\n    > В");
        case(back, "> А|", "> А|");
    }
    #[test]
    fn buttons_edit_the_right_place() {
        case(|t, c| add_row(t, c, Add::Star, None), "> А|\n    К: да", "> А\n    * |\n    К: да");
        case(|t, c| add_tag(t, c, "если пройдено 10"), "> А\n    * К: да|", "> А\n    * [если пройдено 10|] К: да");
        case(|t, c| add_tag(t, c, "если пройдено 10"), "> А|\n    [если GetDead() = 0] К: да", "> А\n    [если GetDead() = 0 и пройдено 10|] К: да");
        case(|t, c| add_tag(t, c, "один раз"), "> А|", "> А\n    [один раз|] ");
        case(|t, c| add_go(t, c, "конец"), "> А\n    К:| да", "> А\n    К: да  → конец|");
        case(|t, c| set_mood(t, c, "злость"), "    [если GetDead() = 0] К (радость 70): да|", "    [если GetDead() = 0] К (злость)|: да");
        case(|t, c| set_mood(t, c, ""), "    К (радость 70): да|", "    К|: да");
        // Раскраска покрывает текст целиком и по порядку, даже если он набран наполовину.
        for t in ["> А #m → к\n    * [если x] К (злость): да → назад\n→ #m\n\nпросто", "[", "* ", ">", "    [если [REFR:01]: a() = 1", "К: → "] {
            let j = paint(t, &[Fault { line: 0, text: String::new() }], 400.0, 8.0);
            let mut at = 0usize;
            for s in &j.sections { let (a, b): (usize, usize) = (s.byte_range.start.into(), s.byte_range.end.into()); assert_eq!(a, at, "{t}"); at = b; }
            assert_eq!(at, t.len(), "{t}");
        }
    }
    #[test]
    fn a_conversation_is_walked_through() {
        let (asks, _) = parse("> Да?\n    К: Что?\n    > Раз\n        К: Один.  → назад\n    > Два\n        * [если пройдено 10] К: Второй.  → конец\n        * К: Нет.  → назад");
        let say = |at| choices(&asks, at).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(say(None), ["Да?"]);
        assert_eq!(say(Some((0, 0))), ["Раз", "Два  [если пройдено 10]", "Два"]);
        assert_eq!(say(Some((1, 0))), say(Some((0, 0))), "назад — к тем же вариантам");
        assert!(say(Some((2, 0))).is_empty());
    }
}
