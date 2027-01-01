//! Клавиши редактора кода, которых нет у обычного поля: строки, отступ, комментарий, поиск. Места в тексте — в знаках, как у egui.
use super::keys::Bound;
use super::*;
use eframe::egui::text::{CCursor, CCursorRange};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op { Comment, Up, Down, Copy, Remove, Indent, Outdent }

/// Пометки, по которым CK узнаёт свои фрагменты: снять с них точку с запятой — потерять код.
fn mark(line: &str) -> bool {
    let l = line.trim_start().to_ascii_uppercase();
    [";BEGIN ", ";END ", ";NEXT FRAGMENT"].iter().any(|m| l.starts_with(m))
}
/// Правка целых строк, которых касается выделение. Возвращает текст и новое выделение; `None` — делать нечего.
pub fn apply(text: &str, sel: (usize, usize), op: Op) -> Option<(String, (usize, usize))> {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    let starts: Vec<usize> = lines.iter().scan(0, |at, l| { let s = *at; *at += l.chars().count() + 1; Some(s) }).collect();
    let line = |at: usize| starts.partition_point(|s| *s <= at) - 1;
    let a = line(sel.0);
    // Выделение, которое кончается в начале строки, саму эту строку не берёт.
    let b = if sel.1 > sel.0 && starts[line(sel.1)] == sel.1 { line(sel.1) - 1 } else { line(sel.1) };
    let len = |v: &[String]| v.iter().map(|l| l.chars().count() + 1).sum::<usize>();
    let mut to = sel;
    match op {
        Op::Up => {
            if a == 0 { return None }
            let d = len(&lines[a - 1..a]);
            lines[a - 1..=b].rotate_left(1);
            to = (sel.0 - d, sel.1 - d);
        }
        Op::Down => {
            if b + 1 >= lines.len() { return None }
            let d = len(&lines[b + 1..b + 2]);
            lines[a..=b + 1].rotate_right(1);
            to = (sel.0 + d, sel.1 + d);
        }
        Op::Copy => {
            let v = lines[a..=b].to_vec();
            let d = len(&v);
            lines.splice(b + 1..b + 1, v);
            to = (sel.0 + d, sel.1 + d);
        }
        Op::Remove => {
            let col = sel.0 - starts[a];
            lines.drain(a..=b);
            if lines.is_empty() { lines.push(String::new()) }
            let n = a.min(lines.len() - 1);
            let at = len(&lines[..n]) + col.min(lines[n].chars().count());
            to = (at, at);
        }
        Op::Comment | Op::Indent | Op::Outdent => {
            let full = |l: &String| !l.trim().is_empty() && !mark(l);
            let all = lines[a..=b].iter().filter(|l| full(l)).all(|l| l.trim_start().starts_with(';'));
            let left = lines[a..=b].iter().filter(|l| full(l)).map(|l| l.len() - l.trim_start().len()).min()?;
            for i in a..=b {
                let l = &mut lines[i];
                if !full(l) { continue }
                let was = l.chars().count() as i64;
                match op {
                    Op::Comment if all => {
                        let at = l.find(';').unwrap();
                        l.replace_range(at..at + if l[at + 1..].starts_with(' ') { 2 } else { 1 }, "");
                    }
                    Op::Comment => l.insert_str(left, "; "),
                    Op::Indent => l.insert(0, '\t'),
                    _ => {
                        let n = if l.starts_with('\t') { 1 } else { l.chars().take(4).take_while(|c| *c == ' ').count() };
                        l.replace_range(..n, "");
                    }
                }
                let d = l.chars().count() as i64 - was;
                // Начало выделения едет вместе со своей строкой, но не раньше её начала.
                if i == a { to.0 = (to.0 as i64 + d).max(starts[a] as i64) as usize }
                to.1 = (to.1 as i64 + d).max(to.0 as i64) as usize;
            }
        }
    }
    let new = lines.join("\n");
    (new != text).then_some((new, to))
}
fn low(t: &str) -> Vec<char> {
    t.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}
/// Следующее место от `from` или предыдущее перед ним; у конца поиск идёт по кругу. Регистр не важен.
pub fn find(text: &str, q: &str, from: usize, back: bool) -> Option<usize> {
    let (t, q) = (low(text), low(q));
    if q.is_empty() || q.len() > t.len() { return None }
    let at = |i: &usize| t[*i..*i + q.len()] == q[..];
    let last = t.len() - q.len();
    if back {
        (0..=last).rev().filter(|i| i + q.len() <= from).find(at).or_else(|| (0..=last).rev().find(at))
    } else {
        (from..=last).find(at).or_else(|| (0..=last).find(at))
    }
}
/// Заменить всё; возвращает и сколько раз.
pub fn swap_all(text: &str, q: &str, new: &str) -> (String, usize) {
    let (t, c, w) = (text.chars().collect::<Vec<_>>(), low(text), low(q));
    let (mut out, mut i, mut n) = (String::new(), 0, 0);
    while i < t.len() {
        if !w.is_empty() && c[i..].starts_with(&w) { out += new; i += w.len(); n += 1 } else { out.push(t[i]); i += 1 }
    }
    (out, n)
}
/// Слово под курсором и то, что стоит перед ним через точку.
pub fn word_at(text: &str, at: usize) -> Option<(Option<String>, String)> {
    let t: Vec<char> = text.chars().collect();
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let word = |mut a: usize| { while a > 0 && part(t[a - 1]) { a -= 1 } let b = (a..t.len()).find(|i| !part(t[*i])).unwrap_or(t.len()); (a, t[a..b].iter().collect::<String>()) };
    let (a, w) = word(at.min(t.len()));
    if w.is_empty() { return None }
    let owner = (a > 1 && t[a - 1] == '.').then(|| word(a - 1).1).filter(|o| !o.is_empty());
    Some((owner, w))
}
/// Строка, где это имя объявлено: функция, событие, свойство или состояние.
pub fn defined(text: &str, name: &str) -> Option<u32> {
    text.lines().position(|l| {
        let l = l.split(';').next().unwrap_or("");
        let v: Vec<&str> = l.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
        v.windows(2).any(|w| ["function", "event", "property", "state"].iter().any(|k| w[0].eq_ignore_ascii_case(k)) && w[1].eq_ignore_ascii_case(name)) && !v[0].to_ascii_lowercase().starts_with("end")
    }).map(|n| n as u32 + 1)
}
/// Что выделено в поле.
pub fn selection(ctx: &egui::Context, id: egui::Id) -> Option<(usize, usize)> {
    let r = egui::text_edit::TextEditState::load(ctx, id)?.cursor.char_range()?;
    let (a, b): (usize, usize) = (r.primary.index.into(), r.secondary.index.into());
    Some((a.min(b), a.max(b)))
}
pub fn select(ctx: &egui::Context, id: egui::Id, (a, b): (usize, usize)) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
    st.store(ctx, id);
}
/// Клавиши поля с кодом. Зовётся до того, как поле само их увидит; `true` — текст изменился.
pub fn edit(ui: &Ui, id: egui::Id, text: &mut String, keys: &Bound) -> bool {
    if !ui.memory(|m| m.has_focus(id)) { return false }
    let ctx = ui.ctx();
    let Some(sel) = selection(ctx, id) else { return false };
    let own = [(Cmd::Comment, Op::Comment), (Cmd::LineUp, Op::Up), (Cmd::LineDown, Op::Down), (Cmd::LineCopy, Op::Copy), (Cmd::LineRemove, Op::Remove)];
    let mut op = own.into_iter().find(|x| keys.hit(ctx, x.0)).map(|x| x.1);
    // Tab у самого поля заменил бы выделенные строки одним отступом.
    let many = text.chars().skip(sel.0).take(sel.1 - sel.0).any(|c| c == '\n');
    if many && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, K::Tab)) { op = Some(Op::Outdent) }
    if many && ui.input_mut(|i| i.consume_key(Modifiers::NONE, K::Tab)) { op = Some(Op::Indent) }
    let Some((new, to)) = op.and_then(|op| apply(text, sel, op)) else { return false };
    *text = new;
    select(ctx, id, to);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Текст с выделением между чёрточками: так виднее, что куда уехало.
    fn go(t: &str, op: Op) -> String {
        let v: Vec<&str> = t.split('|').collect();
        let (a, b) = if v.len() == 3 { (v[0].chars().count(), (v[0].to_string() + v[1]).chars().count()) } else { let n = v[0].chars().count(); (n, n) };
        let Some((new, (a, b))) = apply(&v.concat(), (a, b), op) else { return "—".into() };
        let c: Vec<char> = new.chars().collect();
        let s = |r: std::ops::Range<usize>| c[r].iter().collect::<String>();
        if a == b { format!("{}|{}", s(0..a), s(a..c.len())) } else { format!("{}|{}|{}", s(0..a), s(a..b), s(b..c.len())) }
    }
    #[test]
    fn whole_lines_are_edited_and_the_selection_follows() {
        assert_eq!(go("один\nд|ва\nтри", Op::Up), "д|ва\nодин\nтри");
        assert_eq!(go("один\nд|ва\nтри", Op::Down), "один\nтри\nд|ва");
        assert_eq!((go("|a\nb", Op::Up), go("a\nb|", Op::Down)), ("—".into(), "—".into()), "дальше края некуда");
        assert_eq!(go("a\n|b\nc|\nd", Op::Up), "|b\nc|\na\nd");
        // Выделение до начала строки её не захватывает.
        assert_eq!(go("|a\n|b\nc", Op::Down), "b\n|a\n|c");
        assert_eq!(go("a|b\nc", Op::Copy), "ab\na|b\nc");
        assert_eq!((go("a\nbbb|b\nc", Op::Remove), go("a|", Op::Remove), go("a\nbb|", Op::Remove)), ("a\nc|".into(), "|".into(), "a|".into()));
    }
    #[test]
    fn comments_and_indents_go_both_ways() {
        assert_eq!(apply("\tIf a\n\t\tb()\n\tEndIf", (0, 17), Op::Comment).unwrap().0, "\t; If a\n\t; \tb()\n\t; EndIf", "знак ставится по самой левой строке");
        let on = apply("\ta\n\n\tb", (0, 5), Op::Comment).unwrap();
        assert_eq!(on.0, "\t; a\n\n\t; b", "пустая строка не тронута, отступ сохранён");
        assert_eq!(apply(&on.0, (0, on.0.chars().count()), Op::Comment).unwrap().0, "\ta\n\n\tb");
        assert_eq!(apply("; a\nb", (0, 5), Op::Comment).unwrap().0, "; ; a\n; b", "не всё закомментировано — значит, комментируем");
        // Пометки фрагментов CK остаются на месте.
        let f = ";BEGIN CODE\nx()\n;END CODE";
        assert_eq!(apply(f, (0, f.len()), Op::Comment).unwrap().0, ";BEGIN CODE\n; x()\n;END CODE");
        assert!(apply(";END CODE", (0, 9), Op::Comment).is_none());
        assert_eq!((go("|a\nb|", Op::Indent), go("a\n   | b", Op::Outdent)), ("\t|a\n\tb|".into(), "a\n|b".into()));
    }
    #[test]
    fn search_goes_round_and_ignores_case() {
        let t = "Жук ЖУК жук";
        assert_eq!((find(t, "жук", 0, false), find(t, "жук", 3, false), find(t, "жук", 9, false)), (Some(0), Some(4), Some(0)));
        assert_eq!((find(t, "жук", 8, true), find(t, "жук", 0, true), find(t, "нет", 0, false), find(t, "", 0, false)), (Some(4), Some(8), None, None));
        assert_eq!(swap_all(t, "жук", "x"), ("x x x".into(), 3));
        assert_eq!(swap_all("aaa", "aa", "a"), ("aa".into(), 1));
    }
    #[test]
    fn a_word_leads_to_its_definition() {
        let t = "Int Function Add(Int a)\n; Function Gone()\nEndFunction\nActor Property Boss Auto\nGame.GetPlayer()";
        assert_eq!((defined(t, "add"), defined(t, "BOSS"), defined(t, "gone"), defined(t, "a")), (Some(1), Some(4), None, None));
        let at = |w: &str| t[..t.find(w).unwrap()].chars().count() + 1;
        assert_eq!(word_at(t, at("GetPlayer")), Some((Some("Game".into()), "GetPlayer".into())));
        assert_eq!(word_at(t, at("Boss")), Some((None, "Boss".into())));
        assert_eq!(word_at("a  b", 2), None);
    }
}
