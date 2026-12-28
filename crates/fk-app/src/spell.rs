//! Правописание в текстах мода. В CK это галочка «Spell Check» в настройках; здесь — отчёт меню «Проверить».
//!
//! Словарь берётся у самой Windows. Имена и места Скайрима ей неизвестны, поэтому верным считается любое слово, которое уже есть
//! в текстах других загруженных плагинов, и слова из словаря пользователя.
use fk_core::reports::{Line, Report};
use fk_core::session::Session;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};

/// Кто знает слова. Настоящий спрашивает Windows, в тестах его заменяет простой.
pub trait Speller {
    /// `None` — слово верное, иначе похожие слова. Ошибка — языка в системе нет.
    fn wrong(&mut self, word: &str, tag: &str) -> anyhow::Result<Option<Vec<String>>>;
}

/// Слова текста без разметки игры: `<Alias=Player>`, `[pagebreak]`, `<font face='…'>` словами не считаются.
pub fn words(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let (mut from, mut tag): (Option<usize>, Option<char>) = (None, None);
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if let Some(end) = tag {
            if c == end { tag = None }
            continue;
        }
        let inner = matches!(c, '\'' | '’' | '-') && from.is_some();
        if c.is_alphanumeric() || c == '_' || inner { from.get_or_insert(i); continue }
        if let Some(a) = from.take() { out.push(text[a..i].trim_end_matches(['\'', '’', '-'])) }
        tag = match c { '<' => Some('>'), '[' => Some(']'), _ => None };
        // Скобка без пары — обычный знак, а не разметка до конца текста.
        if tag.is_some_and(|t| !text[i..].contains(t)) { tag = None }
    }
    // Числа, номера и сокращения прописными проверять нечего.
    out.retain(|w| w.chars().count() > 1 && w.chars().all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-')) && w.chars().any(|c| c.is_lowercase()));
    out
}
/// Язык слова: кириллица — русский, латиница — язык текстов игры, а если он не на латинице, английский.
fn tag(word: &str, game: &str) -> Option<&'static str> {
    if word.chars().any(|c| ('а'..='я').contains(&c) || ('А'..='Я').contains(&c) || matches!(c, 'ё' | 'Ё')) { return Some("ru-RU") }
    if !word.chars().any(|c| c.is_ascii_alphabetic()) { return None }
    Some(match game { "french" => "fr-FR", "german" => "de-DE", "italian" => "it-IT", "spanish" => "es-ES", "polish" => "pl-PL", "czech" => "cs-CZ", _ => "en-US" })
}
fn file(dir: &Path) -> PathBuf {
    dir.join("words.txt")
}
/// Словарь пользователя: по слову на строку, регистр не важен.
pub fn known(dir: &Path) -> FxHashSet<String> {
    std::fs::read_to_string(file(dir)).unwrap_or_default().lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect()
}
pub fn learn(dir: &Path, word: &str) -> anyhow::Result<()> {
    let mut v: Vec<String> = known(dir).into_iter().chain([word.to_lowercase()]).collect();
    v.sort();
    v.dedup();
    std::fs::create_dir_all(dir)?;
    fk_core::plugin::write_atomic(&file(dir), v.join("\r\n").as_bytes())
}

/// Отчёт по текстам активного плагина: первая ячейка строки — само слово.
pub fn report(s: &Session, game: &str, own: &FxHashSet<String>, sp: &mut dyn Speller) -> anyhow::Result<Report> {
    let mine = s.texts(true);
    let keys: FxHashSet<_> = mine.iter().map(|t| (t.key, t.path.clone())).collect();
    let others = s.texts(false);
    let seen: FxHashSet<String> = others.par_iter().filter(|t| !keys.contains(&(t.key, t.path.clone()))).flat_map_iter(|t| words(&t.text).into_iter().map(|w| w.to_lowercase()).collect::<Vec<_>>()).collect();
    let mut answers: FxHashMap<String, Option<String>> = FxHashMap::default();
    let mut gone: Vec<&str> = vec![];
    let mut r = Report::new(&[t!("Слово"), t!("Похожие"), t!("Где"), t!("Поле"), t!("Текст")]);
    for t in &mine {
        let mut here = FxHashSet::default();
        for w in words(&t.text) {
            let low = w.to_lowercase();
            if own.contains(&low) || seen.contains(&low) || !here.insert(low) { continue }
            let Some(l) = tag(w, game).filter(|l| !gone.contains(l)) else { continue };
            let a = match answers.get(w) {
                Some(a) => a.clone(),
                None => {
                    let a = match sp.wrong(w, l) { Ok(a) => a.map(|v| v.join(", ")), Err(_) => { gone.push(l); continue } };
                    answers.insert(w.to_string(), a.clone());
                    a
                }
            };
            if let Some(hints) = a { r.lines.push(Line { key: Some(t.key), cells: vec![w.to_string(), hints, s.describe(t.key), t.label.clone(), t.text.replace(['\r', '\n'], " ")] }) }
        }
    }
    // Молчать о непроверенном языке нельзя: пустая таблица выглядела бы как «ошибок нет».
    for l in gone.into_iter().rev() { r.lines.insert(0, Line { key: None, cells: vec![l.to_string(), String::new(), String::new(), String::new(), t!("Слова на этом языке не проверены: в Windows его нет. Добавить: Параметры → Время и язык → Язык и регион").to_string()] }) }
    Ok(r)
}

/// Проверка правописания Windows.
#[cfg(windows)]
pub mod system {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::REGDB_E_CLASSNOTREG;
    use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub struct Own {
        make: ISpellCheckerFactory,
        by: std::collections::HashMap<String, Option<ISpellChecker>>,
    }
    impl Own {
        /// Только для потока, который и будет проверять: объекты Windows привязаны к нему.
        pub fn new() -> anyhow::Result<Own> {
            // SAFETY: повторная инициализация в том же потоке разрешена и лишь возвращает другой код.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                // Службы нет в Wine и в Windows старше восьмой: одно число вместо причины никому не поможет.
                let make = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| if e.code() == REGDB_E_CLASSNOTREG { anyhow::anyhow!(t!("правописание проверяет Windows, а здесь её проверки нет")) } else { e.into() })?;
                Ok(Own { make, by: Default::default() })
            }
        }
    }
    impl super::Speller for Own {
        fn wrong(&mut self, word: &str, tag: &str) -> anyhow::Result<Option<Vec<String>>> {
            let make = &self.make;
            // SAFETY: строки живут до конца вызова, выделенные системой возвращаются ей же.
            unsafe {
                let c = self.by.entry(tag.to_string()).or_insert_with(|| {
                    let t = HSTRING::from(tag);
                    make.IsSupported(&t).is_ok_and(|x| x.as_bool()).then(|| make.CreateSpellChecker(&t).ok()).flatten()
                });
                let Some(c) = c else { anyhow::bail!("{tag}") };
                let w = HSTRING::from(word);
                let mut first = None;
                if c.Check(&w)?.Next(&mut first).is_err() || first.is_none() { return Ok(None) }
                let mut hints = vec![];
                if let Ok(list) = c.Suggest(&w) {
                    while hints.len() < 4 {
                        let mut one = [PWSTR::null()];
                        let mut got = 0;
                        if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 { break }
                        hints.push(one[0].to_string().unwrap_or_default());
                        CoTaskMemFree(Some(one[0].0 as _));
                    }
                }
                Ok(Some(hints.into_iter().filter(|h| !h.is_empty()).collect()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fk_core::session::{ActiveSpec, EOp, EVal};
    use fk_core::tree::Val;
    #[test]
    fn markup_numbers_and_capitals_are_not_words() {
        assert_eq!(words("<Alias=Player>, найди <font face='$HandwrittenFont'>меч-кладенец</font>. [pagebreak] Don't go! ПТС 3-й x2 <b"), ["найди", "меч-кладенец", "Don't", "go"]);
        assert_eq!((tag("меч", "english"), tag("sword", "russian"), tag("épée", "french"), tag("剣", "japanese")), (Some("ru-RU"), Some("en-US"), Some("fr-FR"), None));
    }
    /// Слова из других плагинов и своего словаря не ошибки; язык, которого в системе нет, назван, а не пропущен молча.
    #[test]
    fn slips_are_found_and_names_are_learned() {
        struct Fake;
        impl Speller for Fake {
            fn wrong(&mut self, w: &str, tag: &str) -> anyhow::Result<Option<Vec<String>>> {
                anyhow::ensure!(tag != "en-US", "нет");
                Ok((!["дай", "мне"].contains(&w)).then(|| vec!["меч".into()]))
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::load(dir.path(), &[], ActiveSpec::New { name: "Sp.esp".into(), light: false, version: 1.7 }, "russian").unwrap();
        let k = s.create(*b"MISC", "Thing").unwrap();
        s.edit(k, &[EOp::Set("Name".into(), EVal::Val(Val::Str("дай мне мечь, Хальдор, мечь sword".into())))]).unwrap();
        let find = |own: &FxHashSet<String>| report(&s, "russian", own, &mut Fake).unwrap().lines.into_iter().map(|l| (l.key.is_some(), l.cells[0].clone(), l.cells[1].clone())).collect::<Vec<_>>();
        assert_eq!(find(&Default::default()), [(false, "en-US".to_string(), String::new()), (true, "мечь".into(), "меч".into()), (true, "Хальдор".into(), "меч".into())]);
        learn(dir.path(), "Хальдор").unwrap();
        learn(dir.path(), "хальдор").unwrap();
        assert_eq!(known(dir.path()).len(), 1);
        assert_eq!(find(&known(dir.path())).len(), 2);
    }
    /// Настоящий словарь Windows, если он в системе есть.
    #[cfg(windows)]
    #[test]
    fn windows_knows_simple_words() {
        let Ok(mut w) = system::Own::new() else { return };
        for (tag, good, bad) in [("en-US", "sword", "swrod"), ("ru-RU", "молоко", "малоко")] {
            let Ok(a) = w.wrong(good, tag) else { println!("языка {tag} в системе нет"); continue };
            assert_eq!(a, None, "{good}");
            assert!(w.wrong(bad, tag).unwrap().is_some_and(|h| h.iter().any(|x| x == good)), "{bad}");
            println!("{tag}: проверено");
        }
    }
}
