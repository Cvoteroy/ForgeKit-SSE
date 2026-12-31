# ForgeKit fork · [English](#english) · [Русский](#русский)

## English

Compared with upstream `main` (`fa61d97`), this fork adds two features under **Quest → Aliases**.

### Player shortcut

Select a reference alias and choose **Player** in the fill menu, just above **Specific Reference**. This works for individual aliases even when the group tree is off. The option is enabled when `Skyrim.esm` is loaded.

ForgeKit sets **Specific Reference → PlayerRef** (`00000014`) without opening the reference picker. Existing aliases that point directly to PlayerRef also display **Player**. **Unique NPC → Player** (`00000007`) remains a separate choice.

### Edit numbered aliases as a group

If a quest has twelve slots named `Slot00` through `Slot11`, you can add an inventory item to all twelve in one edit. You can still select `Slot04` to give just that alias an extra item.

ForgeKit groups two or more aliases of the same kind when their names share a case-sensitive prefix followed by digits. Gaps are fine. Reference and location aliases form separate groups. Opening the tree leaves names and fill order untouched. The plugin stores ordinary aliases without extra group data.

- **Navigate.** Click the arrow to expand or collapse a group. Click its name to edit the group, or a member to edit it individually. Turn off **Group tree** to change the fill order.
- **Edit together.** The group panel uses the lowest-numbered member as its starting point. Only the setting you change applies to everyone. You can undo the group edit in one step. If lists differ, edit existing entries individually.
- **Manage members.** Create a group, include existing aliases, rename the group or renumber members from `00` while keeping their alias IDs. Growing a group copies fields and scripts from the lowest-numbered member. Shrinking it proposes removing the highest numbers first. ForgeKit lists the affected aliases and blocks deletion if it finds references to them.
- **Spot differences.** A warning on the right shows how many members differ from the most common configuration. Hover over a marked member to see which fields differ. In the example above, only `Slot04` is marked if the other eleven match. If several configurations tie for first place, all members are marked.

## Русский

По сравнению с веткой `main` исходного проекта (`fa61d97`) в разделе **Квест → Алиасы** появились две возможности.

### Быстрый выбор игрока

Выберите ссылочный алиас и откройте список «Как заполняется». Пункт **«Игрок»** находится прямо перед «Конкретным объектом». Он доступен при загруженном `Skyrim.esm` и работает для отдельных алиасов даже при выключенном дереве групп.

Редактор сразу устанавливает «Конкретный объект → PlayerRef» (`00000014`) без окна поиска. Если алиас уже указывает напрямую на PlayerRef, в списке тоже отображается «Игрок». Вариант «Уникальный NPC → Player» (`00000007`) остаётся доступен отдельно.

### Групповая правка нумерованных алиасов

Если в квесте двенадцать слотов от `Slot00` до `Slot11`, теперь можно за один раз добавить предмет в инвентарь всех двенадцати. А если дополнительный предмет нужен только `Slot04`, его по-прежнему можно выбрать отдельно.

ForgeKit объединяет в группу два и более алиаса одного типа, если у них совпадает часть имени перед конечными цифрами. Регистр важен, пропуски в нумерации допустимы. Ссылки и локации группируются отдельно. Открытие дерева сохраняет имена и порядок заполнения. В плагине остаются обычные алиасы без дополнительных данных о группах.

- **Навигация.** Стрелка раскрывает и сворачивает группу. Клик по названию открывает общие настройки, клик по участнику — его собственные. Чтобы изменить порядок заполнения, отключите «Дерево групп».
- **Общие настройки.** Панель показывает значения участника с наименьшим номером в имени. На всех распространяется только изменённая настройка. Правку можно отменить одним действием. Если состав списков различается, существующие элементы нужно править по отдельности.
- **Состав группы.** Можно создать группу, включить в неё существующие алиасы, изменить общее имя или перенумеровать участников с `00`, сохранив их AliasID. При расширении группы редактор копирует поля и скрипты участника с наименьшим номером. При сокращении предлагает удалить алиасы с конца нумерации. Перед удалением показывает список и блокирует операцию, если находит ссылки на эти алиасы.
- **Расхождения.** Значок справа от группы показывает, сколько участников отличаются от самого распространённого варианта. Наведите курсор на значок у участника, чтобы увидеть различающиеся поля. В примере выше отметка появится только у `Slot04`, если остальные одиннадцать одинаковы. Если несколько вариантов делят первое место по частоте, отметки получат все участники.
