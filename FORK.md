# ForgeKit fork · [English](#english) · [Русский](#русский)

## English

This fork adds the following features to upstream `main` at `1442f3c`.

| Feature | Where to find it | Implementation commit |
| --- | --- | --- |
| [Script colors and filters](#script-colors-and-filters) | Scripts → With source only / Active plugin only | [`0c93871`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/0c93871fbdfa11b0a2c9b2f03afdbe916a234817) |
| [Search for a record type](#search-for-a-record-type) | New record → Type | [`c73a1c5`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/c73a1c5525b4d82ccaa2bf1690ddde5f40466981) |
| [Player shortcut](#player-shortcut) | Quest → Aliases → Fill type | [`63d1fc3`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/63d1fc3842fba89986afee3c87bff49f72146eb0) |
| [Numbered alias groups](#numbered-alias-groups) | Quest → Aliases → Group tree | [`47bdf59`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/47bdf59f261cc8dba70499aa2349b5f24511d38a) |

### Script colors and filters

In **Scripts**, the list uses the default text color when ForgeKit finds a `.psc` file and dim gray when it finds only a `.pex`. Hover over a name to check source availability. Compilation errors appear on the editor tab and leave the list color unchanged. The list includes sources from `Scripts.zip` and compiled scripts from indexed BSA archives. Use **Refresh** after adding files outside ForgeKit.

Both filters start off and work together with the name search.

- **With source only** hides scripts without a `.psc`. A saved `MyQuest.psc` stays visible even before its first build.
- **Active plugin only** shows scripts attached to records or aliases in the active plugin, including fragment scripts. A helper called only from Papyrus code will be missing unless it also has a direct attachment. A script can appear for multiple plugins.

### Search for a record type

Press `Ctrl+N` and open **Type**. Start typing immediately to narrow the list of types you can create. Each row shows the name in the current interface language and the four-character record code.

| Try typing | What matches |
| --- | --- |
| `ques` | **Quest · QUST** in English |
| `qust` | The quest type in any interface language |
| `que qu` | **Quest · QUST** because the name contains `que` and the code contains `qu` |

The search ignores case. Every space-separated term must match somewhere in the same row, in any order. Click a result to select it and return to **EditorID**. You can enter the ID before choosing the type. Your text stays in place.

Press `Esc` to close the list without changing the selection. Clear the search or reopen the list to browse all available types from the top.

### Player shortcut

In **Quest → Aliases**, select a reference alias and choose **Player** under **Fill type**. ForgeKit assigns the player immediately, without opening the reference picker. The shortcut works with **Group tree** on or off. Load `Skyrim.esm` to enable it.

| Choice | What the plugin stores |
| --- | --- |
| **Player** | **Specific reference** pointing to `PlayerRef` (`00000014`), the player in the world |
| **Unique actor → Player** | A unique actor fill using the base NPC record `Player` (`00000007`) |

Existing aliases that point directly to `PlayerRef` also display **Player**. To pick a different reference, switch to **Specific reference** and choose the target.

### Numbered alias groups

For a quest with twelve follower slots, select **Slot (12)** to add an inventory item to all twelve. Select **Slot04** to give just that follower an extra item. A group edit can be undone in one step.

#### How the tree finds groups

Enable **Group tree** in **Quest → Aliases**. ForgeKit groups two or more aliases of the same kind when their names share a case-sensitive prefix followed by digits.

- `Slot00`, `Slot01` and `Slot04` form one group even with gaps in the numbering.
- `slot02` has a different prefix. `Slot` has no number. Neither joins that group.
- Reference and location aliases always form separate groups.

Click the arrow to expand or collapse a group. Click its name to edit the group without toggling it. Turn the tree off to change the fill order. Switching views preserves names and order. The plugin stores ordinary aliases, with no extra group data.

#### Editing and comparing members

The group panel starts from the lowest-numbered member. Only the setting you change applies to everyone. For example, changing a flag preserves each member’s inventory. If lists differ, edit existing entries on individual members.

The warning count on the right shows how many members differ from the most common configuration. Hover over the group warning for a summary or a member warning for the fields that differ. If only `Slot04` has the extra item, the group shows **⚠ 1**. If multiple configurations tie for first place, all members are marked.

#### Managing membership

| Action | Result |
| --- | --- |
| **+ Group** | Choose reference or location aliases, a base name such as `Slot` and a total of 2–999 members. The base name cannot end in a digit. Existing matches count toward the total. |
| **+ To group…** | Bring existing aliases into the group by renaming them. They keep their fields, scripts and alias IDs. |
| Change the base name | Replace the common prefix and keep the existing numeric suffixes. |
| **Renumber** | Close gaps by numbering names from `00`. Existing alias IDs stay the same. |
| Increase the count | Copy fields and scripts from the lowest-numbered member into new aliases with their own IDs. Resizing also renumbers names from `00`. |
| Decrease the count | Review the highest-numbered members proposed for removal. ForgeKit blocks deletion if it finds references to them. |

#### Groups in the Story graph

Each member is a separate role. Moving or removing a wait node leaves the numbered alias in its group. Renaming the group keeps existing script properties bound to the same alias IDs.

When you grow a group, check the lowest-numbered member first. If `Slot00` has a wait script, each new member gets its own wait node too. Undo the resize to remove those copies.

## Русский

Возможности форка по сравнению с веткой `main` исходного проекта на коммите `1442f3c`.

| Возможность | Где найти | Коммит реализации |
| --- | --- | --- |
| [Цвета и фильтры скриптов](#цвета-и-фильтры-скриптов) | Скрипты → Только с исходниками / Только из активного плагина | [`0c93871`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/0c93871fbdfa11b0a2c9b2f03afdbe916a234817) |
| [Поиск типа записи](#поиск-типа-записи) | Новая запись → Тип | [`c73a1c5`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/c73a1c5525b4d82ccaa2bf1690ddde5f40466981) |
| [Быстрый выбор игрока](#быстрый-выбор-игрока) | Квест → Алиасы → Как заполняется | [`63d1fc3`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/63d1fc3842fba89986afee3c87bff49f72146eb0) |
| [Группы нумерованных алиасов](#группы-нумерованных-алиасов) | Квест → Алиасы → Дерево групп | [`47bdf59`](https://github.com/Cvoteroy/ForgeKit-SSE/commit/47bdf59f261cc8dba70499aa2349b5f24511d38a) |

### Цвета и фильтры скриптов

На вкладке **«Скрипты»** обычный цвет имени в списке означает, что ForgeKit нашёл `.psc`, приглушённый серый — что найден только `.pex`. При наведении на имя появляется подсказка о наличии исходника. Ошибки компиляции отмечаются на вкладке открытого скрипта и не меняют цвет в списке. Учитываются исходники из `Scripts.zip` и скрипты из проиндексированных архивов BSA. Если добавили файлы вне ForgeKit, нажмите **«Обновить»**.

Оба фильтра по умолчанию выключены. Их можно сочетать друг с другом и с поиском по имени.

- **«Только с исходниками»** скрывает скрипты без `.psc`. Например, сохранённый `MyQuest.psc` виден в списке ещё до первой компиляции.
- **«Только из активного плагина»** показывает скрипты записей, алиасов и фрагментов активного плагина. Если вспомогательный скрипт только вызывается из кода Papyrus и нигде не прикреплён, он в выборку не попадёт. Один скрипт может использоваться в нескольких плагинах.

### Поиск типа записи

Нажмите `Ctrl+N`, раскройте список **«Тип»** и сразу начните печатать. Поиск отбирает доступные для создания типы записей. В каждой строке видны название на языке интерфейса и четырёхсимвольный код типа.

| Что ввести | Что найдётся |
| --- | --- |
| `квес` | **Квест · QUST** в русском интерфейсе |
| `qust` | Тип записи квеста на любом языке интерфейса |
| `кве qu` | **Квест · QUST**, потому что `кве` входит в название, а `qu` — в код |

Регистр и порядок слов не важны. Все части запроса, разделённые пробелами, должны встретиться в одной строке. Щёлкните по результату, чтобы выбрать тип и вернуться в поле **EditorID**. Если вы уже ввели идентификатор, он сохранится.

Нажмите `Esc`, чтобы закрыть список без изменения выбора. Очистите поиск или откройте список заново, чтобы просмотреть все доступные типы с начала.

### Быстрый выбор игрока

В разделе **«Квест → Алиасы»** выберите ссылочный алиас и в списке **«Как заполняется»** нажмите **«Игрок»**. Редактор сразу назначит игрока без окна выбора объекта. Пункт доступен при загруженном `Skyrim.esm` и работает даже при выключенном дереве групп.

| Вариант | Что сохраняется в плагине |
| --- | --- |
| **Игрок** | Способ заполнения «Конкретный объект» со ссылкой на `PlayerRef` (`00000014`) — игрока в мире |
| **Уникальный NPC → Player** | Способ заполнения «Уникальный NPC» с базовой записью персонажа `Player` (`00000007`) |

Если алиас уже ссылается напрямую на `PlayerRef`, в списке тоже отображается «Игрок». Чтобы назначить другую ссылку, переключитесь на «Конкретный объект» и выберите цель.

### Группы нумерованных алиасов

Допустим, в квесте двенадцать слотов для спутников. Выберите **Slot (12)**, чтобы добавить предмет в инвентарь всех двенадцати. Выберите **Slot04**, чтобы выдать дополнительный предмет только этому спутнику. Общую правку можно отменить одним действием.

#### Как дерево определяет группы

Включите **«Дерево групп»** в разделе **«Квест → Алиасы»**. ForgeKit объединяет два и более алиаса одного вида, если у них совпадает часть имени перед конечными цифрами. Регистр важен.

- `Slot00`, `Slot01` и `Slot04` образуют одну группу даже с пропусками в нумерации.
- У `slot02` другая первая буква, а у `Slot` нет номера. Оба останутся вне этой группы.
- Ссылочные алиасы и алиасы локаций всегда группируются отдельно.

Стрелка раскрывает и сворачивает группу. Клик по названию открывает общие настройки, оставляя ветку в прежнем состоянии. Для изменения порядка заполнения отключите дерево. Само переключение сохраняет имена и порядок. В плагине остаются обычные алиасы без дополнительных данных о группах.

#### Общие правки и сравнение участников

За основу панель группы берёт участника с наименьшим номером в имени. На всех распространяется только изменённая настройка. Например, при изменении флага у каждого участника сохранится собственный инвентарь. Если состав списков различается, существующие элементы нужно править у отдельных участников.

Число справа от группы показывает, сколько участников отличаются от самого распространённого варианта. Наведите курсор на предупреждение у группы, чтобы увидеть сводку, или у участника, чтобы узнать, какие поля расходятся. Если дополнительный предмет есть только у `Slot04`, у группы появится **⚠ 1**. Если несколько вариантов делят первое место по частоте, отметки получат все участники.

#### Управление составом

| Действие | Результат |
| --- | --- |
| **«+ Группа»** | Выберите вид алиасов, базовое имя вроде `Slot` и общее количество от 2 до 999. Имя не должно заканчиваться цифрой. Уже существующие алиасы с подходящими именами входят в это количество. |
| **«+ В группу…»** | Редактор переименует выбранные алиасы, сохранив их поля, скрипты и AliasID. |
| Изменить базовое имя | Заменится общая часть имени. Номера в конце имён сохранятся. |
| **«Упорядочить»** | Нумерация в именах пойдёт подряд с `00`, без изменения AliasID. |
| Увеличить количество | Новые алиасы получат собственные AliasID, а поля и скрипты скопируются от участника с наименьшим номером. При изменении размера группы имена также нумеруются заново с `00`. |
| Уменьшить количество | Перед подтверждением редактор покажет, какие алиасы с наибольшими номерами будут удалены. Если на них найдутся ссылки, редактор заблокирует удаление. |

#### Группы на вкладке «Сюжет»

Каждый участник группы выступает в графе как отдельная роль. При переносе или удалении узла «Ждать» алиас остаётся в группе. При переименовании группы существующие свойства скрипта сохраняют привязку к тем же AliasID.

Перед увеличением группы проверьте участника с наименьшим номером. Если у `Slot00` есть скрипт ожидания, каждый новый участник получит и свой узел «Ждать». Отмена изменения размера уберёт эти копии.
