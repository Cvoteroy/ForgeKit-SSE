//! Моды от начала до конца, как их делал бы моддер: создать записи, заполнить поля, расставить, сохранить, открыть заново и проверить.
//! Каждый шаг — то же действие, что и кнопка программы. Файлов игры здесь нет: вместо `Skyrim.esm` — заменитель с теми номерами,
//! которые зашиты в движок. С `FORGEKIT_MODS=<папка>` готовые моды остаются на диске, и их можно проверить другой программой.
#[path = "../../fk-model/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;
#[path = "mods/kit.rs"]
mod kit;
#[path = "mods/forge.rs"]
mod forge;
#[path = "mods/dungeon.rs"]
mod dungeon;
#[path = "mods/quest.rs"]
mod quest;
#[path = "mods/people.rs"]
mod people;
#[path = "mods/island.rs"]
mod island;
#[path = "mods/show.rs"]
mod show;
#[path = "mods/patch.rs"]
mod patch;
#[path = "mods/bench.rs"]
mod bench;
