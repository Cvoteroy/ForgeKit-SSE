# Changelog

## 0.13.0-alpha.5 — quests as a graph, conversations as text, keyboard shortcuts

A new first tab of the quest window: *Story*. The classic tabs are still there. The result is an ordinary Skyrim quest that does not depend on ForgeKit. Quests made in the Story tab have not been opened in the Creation Kit or played in the game yet: try a small one on a copy first.

**New: the Story tab**
- *The quest as a graph*: start, conversation, wait, step, fork, scene, end. Drag a link from a node to another one, or to an empty place to choose a new node. Stages, conditions, properties and code are written for you; every action is one undo.
- *No aliases to learn*: you choose people, items and places, and aliases are created, reused, moved and removed for you. The *Aliases* tab is still there for fine tuning.
- *Wait* for a character, an item or something in the world: taken, given away, read, used, killed, a trigger entered and six more events, with the game's own script. For a new item it asks where it is: on a character, in a chest or next to a marker.
- *Conversations as text*: player lines, answers, variants, conditions in words, jumps and moods on one sheet. An edit changes only the lines you touched: the other lines keep their FormIDs and voice files.
- *Walk through* a conversation and *Run through* a whole quest inside the editor.
- *Templates*: fetch an item, kill and return, talk and return, a choice with two endings.
- Objective markers are set by themselves. Dead ends, unreachable nodes and objectives that are never completed are listed while you work.
- Any quest opens as a graph, including those of the game. What is not recognised is shown as is and is not changed.

**New: keyboard**
- *Commands* (Ctrl+Shift+P): find any action by its name and run it. *Go to a record* (Ctrl+P): find a record of any type and open it.
- Tabs: Ctrl+Tab and Ctrl+Shift+Tab switch them, Ctrl+W closes a window, a script or a panel, Ctrl+Shift+T brings it back.
- Table: F2 renames, Ctrl+C copies EditorIDs, Page Up/Down, Home and End move, with Shift they select. Shift+F12 shows where a record is used.
- Scripts: F3 and Shift+F3 next and previous match, Ctrl+H replace, Ctrl+G go to line, F12 go to definition, Ctrl+/ comment, Alt+↑↓ move lines, Ctrl+D repeat, Ctrl+Shift+K delete, Tab and Shift+Tab indent.
- World window: Ctrl+A selects everything visible. Ctrl with +, − and 0 changes the size of the whole window. F11 full screen, Ctrl+O other plugins, Ctrl+, settings, mouse side buttons back and forward.
- All of them can be changed in *Edit → Keys*.

**New and changed: rules of the Creation Kit and the game**
- Unique NPCs of a location are listed in its record, as the Creation Kit does, including what a mod takes out of a location of another plugin.
- *Find cover* follows the rules of the Creation Kit: long edges are measured in parts and cut where the wall changes.
- *What drops* matches the game. *Special loot* lists show the better items they can give above the level of the player.
- Spells an NPC takes from leveled lists depend on its skill in each school of magic, not on its level.
- A new *Game Setting* record lists the 3,510 settings the game knows, with their built-in values.
- Replies of a topic are shown in the order in which the game puts them.
- *Start Game Enabled* cannot be switched on for a quest started by a Story Manager event: the game clears it.

**Fixed**
- Editing a reply of the game moved it to the end of its conversation in the game. Plugins saved by earlier versions: such a reply is shown last, move it back to its place.
- A reply of another plugin moved down could end up one place lower in the game.
- Location lists: `PersistAll` no longer gets lists it must not have, disabled and dependent references are listed completely, and untouched references of another plugin's cell follow it to its new location.
- Five condition functions had wrong names (GetIsLockBroken, GetActivationHeight, EPModSkillUsage_IsAdvanceSkill, GetKnockStateEnum, IsFlyingMountPatrolQueued); the faction of CanPayCrimeGold was not shown.
- Ctrl+D and Ctrl+N in a code field of a quest stage acted on the record in the table.
- Scripts: Tab on several selected lines replaced them with a tab; Enter in the search field moved the cursor into the code, so the next Enter changed the script.

## 0.12.0-alpha.5 — quests, right-click menus and the remaining windows

The windows for quests, dialogue, scenes and the story manager, all the right-click menus and the keys of the *View* menu were compared with the Creation Kit; what was missing was added. There was no game in this check either.

**New: quests and dialogue**
- Stages, aliases, scene phases and actors, faction ranks and 14 more kinds of condition parameters are chosen by name instead of a number. A condition is one readable line, such as `GetStage(MillersDebt) < 10`.
- *Fill type* of an alias, as in the windows of the Creation Kit. Changing it removes the fields of the old type.
- Dialogue graph: the conditions of the chosen line with those around it, *Assume that* to try different answers, *Around the topic*, a counter of characters.
- Right-click menus: move or copy lines to another topic, a topic to another branch, a branch, scene or package to another quest. Alias numbers follow the names of the aliases, and aliases the new quest does not have are listed.
- Shared lines (*Shared Info*), a phase inserted before another, copies of scene actions, of aliases with their scripts, of stages and objectives.
- Whole quest: compile all of its scripts, export its dialogue or scenes, all of its code in one list.
- Story manager: drag nodes, change their order, search, properties next to the tree.
- Package procedure tree: a step with everything inside it is copied and pasted, also into another template.

**New: scripts and sound**
- *New property in the script itself*, right from the record: type, array, initial value, description, *Hidden* and *Conditional*. The line is added to the source, the script is compiled and the property is set.
- Properties a record does not set are listed with the value from the script. A new one starts with that value and not with zero.
- *In another program* opens a script in your own editor and reads it again when it is saved there.
- *Play* on a sound descriptor: a random file with its volume, pitch, variance and loop. Reverb records have the usual set of ready-made rooms and a test sound. The reverb algorithm is our own, so the game sounds similar, not identical.
- Voice: who will say a line with this voice, recording with a voice the conditions do not name. Replacing the voice of another plugin's line asks first.

**New: world and navmesh**
- Navmesh: triangle properties, cover of an edge, go to a triangle by number, next warning. The path test knows the height and radius of the body and places that cost more. The keys follow the Creation Kit: `O` preferred, `M` merge, `E` cover, `C` camera; water moved to `Shift+O`.
- *Cell textures*: which textures cover each quarter and how much, replace or remove one (`Shift+I` in the land mode).
- *World → Rebuild location lists* and `forgekit-cli locations` for mods made earlier.
- With the keys of the Creation Kit: sky `6`, fog `Ctrl+5`, trees `Alt+T`, light icons `Ctrl+I`, sound icons `S`, occlusion planes `U`, Havok `Alt+H`, picking `/`. In that set the world window opens with `Ctrl+Shift+5`.

**New: records and windows**
- The table has folders inside every type of record and *edited only*, as the Object Window does. Types can get a colour or be hidden, and such views are saved as templates.
- Preview: wireframe and points, wind, a picture as the background, floor height, a push for a falling body, the levels of detail built into a model. An idle record finds its animation through the behavior graph by itself.
- Collision layers: which layers collide with some and not with others. Perk tree: another perk or skill in the same node. *Duplicate* in the trees of animations, camera paths and the story manager.
- Archive: the list of files is saved and loaded as `.achlist`.
- Deleting lists the records that use what you delete. *What drops* shows weight and price. Weather chances that do not add up to 100 are pointed out and corrected with a button.
- Lists of mistakes can be copied. Esc closes the window in front.

**Fixed**
- Text can be copied between items of a localized plugin: every copy gets its own string number.
- Two lines following the same line could change places after saving.
- Destruction stages keep their numbers in order after moving and copying.
- Object layers survive a change of the ObjectID.
- Copies in the trees of animations and camera paths stand right after the original.
- A model path typed by hand fills the bounds and the list of textures.
- An empty name in the batch edit no longer finds a random record.
- An export without a single line is no longer reported as a success.

## 0.12.0-alpha.4 — tried the way a modder works (test build)

Eight mods were made from start to finish with the functions of the editor and read back by two other programs: a smithy, a dungeon, a quest with voices and scripts, a companion with a face, an island, a set of effects, a patch over other mods and a workbench. Then the program itself was used by mouse and keyboard. There was no game in this check: nothing here proves how a mod behaves in Skyrim. Details: `docs/PRACTICE.md` (in Russian).

**New**
- Locations: the lists of special, persistent, disabled and enable-parent objects and of cells in the location record are kept on every save, as the Creation Kit does. Before, they were not written at all, and the game could not find such objects through the location. Only things touched in this session are changed.
- Choosing a model with the *…* button also fills the list of its textures and the object bounds, if there were none.

**Fixed while making the mods**
- Portals: a portal between two rooms that overlap is linked to the right ones.
- Doors: the arrival marker is placed on the side where the floor and the things of the room are. It was behind the wall for more than half of the real doors we checked (15 of 26, now 3).
- New records get every field the Creation Kit always writes: equip slot of weapons and spells, sound values, scenes, dialogue branches, story manager nodes, relationships, aliases that create an item, skin tone of an NPC.
- New records no longer start with a value that does not exist: blend modes of effect shaders, sky blur of an image space, type of a music track, addon nodes, locks, region data, perk functions. Some tools could not read such a plugin.
- A new race had two records of body slots.
- A duplicated location no longer takes the lists of the original with it.
- *Activate parents*: the flag before the list is written; without it the list was not read.
- Topics of a scene get the kind the game expects in scenes.
- Packages: a procedure added in the plain list turned into an empty branch.

**Fixed while using the program**
- English window: the table was empty until a category was chosen.
- A long list could open at its end after an empty category. Arrow keys in a record picker with nothing found had the same cause.
- Suggested names are selected, so typing replaces them. Text used to be put into the middle of the name.
- Fourteen windows opened over the menu.
- In a narrow panel the fields and the hint of the dialogue graph were cut off.
- Cells are found by coordinates typed as the list shows them: *0, 0*.
- Notes of the world window no longer name an empty file when a texture set has no normal map.
- *No water height* is shown as 3.4e38 and not as 39 digits.

**Fixed in the second look at 0.12** (98 real navmeshes, 10,050 lists)
- Lists: *Paste* looked only at the name of the list. An effect of a spell could be pasted into a perk, a condition into the tabs of a perk, an item of a chest into an outfit, and the record was broken. The make of the items is compared now.
- Lists: an item with text pasted from an ordinary plugin into a localized one turned the text into a random string number. It is refused now.
- Lists: the *⋮* menu is gone where the place is a number: body and head parts, body slots, phonemes, movement types and tint masks of a race, the perk tree, responses, cloud layers, screen effects by time, lists of textures of a model.
- Navmesh passes: *Weld close points* could merge or move the points on the border of an exterior cell, and the neighbor cell no longer matched. Seen on 6 real navmeshes with a larger distance.
- Navmesh passes: a pass that finds nothing leaves the mesh as it was.
- Statics: distant models set by a field of the record or by the *…* button did not raise the *Has Distant LOD* flag, and the game would not use them.
- Races: an attack added from the behavior graph could overwrite the event of another one when some attack had no event.
- Rain: roofs at the edge of the area around the camera could be missed. The hint said that roofs do not stop the rain, though they do.
- Wine and Proton: since 0.12 nothing was drawn, neither the world window nor the preview: the new glow shader used a function Wine does not have.
- *Check → Spelling* says what is missing instead of a bare error number.
- Tests build and pass on Linux too.

## 0.12.0-alpha.3 — inside the windows (test build)

292 windows of the Creation Kit were compared with ForgeKit field by field and button by button. Quests, dialogue and scenes were left out on purpose.

**New**
- Any list in a record: the *⋮* menu moves, duplicates, copies and pastes items, also between records. Conditions can be copied from a recipe to a spell.
- The record picker marks several records with Ctrl+click and adds them at once.
- Every field with a file path has a *…* button: files of the Data folder and of the archives with a search and a picture or the model in the preview. Textures show a small picture next to the path.
- Statics: distant models can be edited at last, and *Auto-populate* finds them by name.
- *Textures of the model's shapes*: shapes are listed by name, each can get another texture set.
- Spells, enchantments, potions and scrolls: *How the player reads it*, with the numbers in place.
- Lighting templates take the light from a cell; impact data sets are filled from another set; a region takes the objects of another one; music tracks take cue points from a `.wav`.
- Races: attacks known to the behavior graph but not set for the race.
- Footstep sets are edited by kind of movement.
- Preview: background color, floor grid, motion speed, events of a motion, the model of a loading screen.
- Several palettes that can be saved to a file and merged. *Check → Objects by cell*. The drop table can be copied.

**Fixed**
- Footstep sets: a step added to the list shifted all the following steps to another kind of movement.
- Collision layers, linked rooms and water currents: the counter did not follow the list.
- The name offered for a new plugin was already taken after the first start.

## 0.12.0-alpha.2 — the last unknown commands of the Creation Kit (test build)

What these commands do was read from the Creation Kit itself, without running it, and checked against the files of the game.

**New**
- *Voice → Lips for all*: lip files for every line shown, only where they are missing or all again. This is *Facial Animation…* of the Creation Kit.
- Navmesh, *Build → Mesh passes…*: weld vertices, connect stairs, remove steep and overlapping triangles, collapse short edges, split long ones, even out triangles, with the sizes of the Creation Kit.
- Navmesh generation: *Build on the landscape too*, the smallest piece, and a button with the sizes of the Creation Kit.
- *Remove found covers* keeps the covers placed by hand. The search does not replace them either.
- *Rooms and portals* uses the tolerance of the Creation Kit, *Water seams* also checks the water models.
- Navmesh tests: *Run away* works without an enemy, *What is visible* leads to a place with a view, *Closest point* leads an NPC there.
- Moon phases in the *Weather* menu. *Settings → Camera in an opened cell*.

**Fixed**
- Splitting an edge of a navmesh keeps the covers of both triangles on their sides.

## 0.12.0-alpha.1 — the rest of the Creation Kit (test build)

**New**
- World window: snow, moss, ash and ice from directional materials (`MATO`) on rocks and buildings, drawn by the game's own shaders.
- World window: rain and snow of the chosen weather, stopped by roofs; moons at night; optional glow of bright places with the threshold and strength from the image space.
- World window: banners and lanterns sway, NPCs breathe. Right click an object → *Motion*: open a door, pull a lever, show any animation of an NPC. Nothing is written to the plugin.
- Camera shots: the view from the camera itself.
- Layers have a colour and can lie inside each other.
- Merged statics: a distant model made of the distant models of the parts, navmesh settings, and rebuilding when a part gets a new model.
- *Check → Spelling*: the texts of your plugin against the dictionary of Windows. Names used by the game are not mistakes.
- *Show → Region borders*. The *Closest point* navmesh test starts from any place you click.

**Fixed**
- Models of a cell could stop loading while everything on screen was moving.
- Body parts: the skeleton now falls when you tick *Fall*. Before, the time ran but the bones stood still.

## 0.11.0-alpha.2 — visual editors

**Changed after comparing with the game files**
- *Default objects*: the lists of all plugins are added up, line by line, as the game's own files require. Only the line you change is written to your plugin; before, the whole list of the last plugin was copied along with its masters.
- Looking at a record no longer changes it. Number fields used to cut values that the game itself uses: perks more than one cell off the grid, clouds denser than 1, animations with 255 loops.
- Screen effects that do not animate can be edited even if they have keys after the end.
- Camera shots: the camera is found in all 76 camera files of the game, including the ones that stand still.
- Rain and snow without a box size are no longer drawn as giant particles, and small flakes are large enough to be seen.
- The path of a camera shot and the mark on a bone are visible: they were hidden on every animated model. Body part data shows the skeleton itself.
- *Skills and perks*: 13 of the game's 20 trees, and the same trees in perk overhauls, opened empty because of garbage in the position of the root. All of them are shown now.
- *Head* in the preview of a race or an NPC looks at the face, not at its side.

**Fixed**
- Hints and messages name the key you have set, not the default one. A changed key for *Show suggestions* works in the script editor.
- *Grid from an object* and *Point at it in the world window* also work in the navmesh, land and region modes, and the grid of an object applies to navmesh and region points.
- *Sizes…* in the large world window opens the sizes without the navmesh mode.
- *Record* of a region shows the record even if its pane was closed.
- Esc closes the list of suggestions and leaves the cursor in the code.
- The copy icon in the color picker is an icon, not a box.

## 0.11.0-alpha.1 — visual editors (test build, published as 0.11.0-alpha.2)

**New** (menu *Gameplay* unless said otherwise)
- *Skills and perks*: the perk tree of a skill on a grid. Drag perks and lines; perks whose conditions do not match the lines are pointed out.
- *Animations* and *Camera paths*: trees with the order of siblings, conditions, moving and adding records.
- *Default objects* (Default Object Manager): the table of forms the engine uses for gold, lockpicks, actions and so on, with filters by type and by what plugins changed.
- *Weather*: colors and clouds by time of day, fog, wind, side light and a strip of the sky for the whole day.
- *Image space modifiers*: screen effects. The keys of an image space adapter on a timeline, with the result shown on a picture or on the last frame of the world window.
- *Face and expressions*, race records: body and head preview for both sexes, expression sliders, tint sets, the table of phonemes.
- Body part data: the list of bones, the chosen one is marked on the model. Camera shots: the path of the camera.
- *Preview* also shows records without a model: water, lens flares, rain and snow, effect shaders, texture sets. Image spaces have a before and after card.
- World window: leaves can be hidden separately from the trees (`V`).

**Fixed**
- A new lens flare: the first sprite was read as the fade distance.
- A new weather is a clear day instead of a black sky.

## 0.10.0-alpha.2

**Changed after comparing with the game files**
- Max heights: all collision layers, disabled objects, mountains several cells away and the default land of the world are counted, as the Creation Kit does. 96–99.9 % of the squares are now identical in 14 of the 16 worlds compared.
- Large references are chosen by radius, as the Creation Kit does, and listed in nearly the same cells. The list is no longer experimental.
- A world record copied into a plugin no longer brings along the large reference lists of its master.
- Flow pictures have the same number of levels as the game's; the brush starts with typical speed and ripple size.
- *Rooms and portals* no longer reports rooms that overlap, which is common in the game, only a room completely inside another.

## 0.10.0-alpha.1 — large world (test build, published as 0.10.0-alpha.2)

**New**
- *World → Heightmap*: the land of a whole world as one map. Brushes, noise, erosion, import and export as PNG, TIFF, 16-bit RAW (the format of the Creation Kit) and R32, with its own undo.
- *World → World navmesh*: generate, finalize, check and remove the navmesh of many cells at once: changed cells, a rectangle, a region, a whole world or all interiors. Navmeshes made by hand are left alone unless you ask.
- *World → Move and delete cells*: move a rectangle of exterior cells with its objects, navmesh, land and settings, or clear it.
- *World → Heights and normals*: max height data with buildings and rocks, land normals.
- *World → What is seen far away*: precomputed visibility of the distant land; the list of large references for master plugins.
- *World → Cell maps*: a picture of every cell from above.
- Distant land: build a single tile, export its mesh to `.obj` and import it back, see which objects weigh the most.
- Navmesh tests: take cover, flee, hide, dodge, line of sight, closest point, straight line. The path test can show cost, heuristic, their sum and the edges it uses.
- Navmesh samples: store the navmesh around one staircase or platform and place it under every object of the same kind.
- Navmesh of the open cell: move the selection to a separate navmesh, remove islands, cover or the whole navmesh, mark as generated automatically.
- Land mode, *Flow*: drag over the water to make it flow in that direction.
- Three more reports: navmeshes, rooms and portals, water seams.
- `forgekit-cli world`: the same jobs without a window, 17 actions.

**Changed**
- Land created next to existing land slopes down from its edge instead of ending in a cliff.
- Navmesh generation follows the setting in the record of a static: *Filter* objects are ignored, *Bounding Box* objects are avoided as a box.

## 0.9.0-alpha.3 (test build, published as part of 0.10.0-alpha.2)

**New**
- *Show → This cell only* in the world window: one exterior cell without its neighbours and distant land. How many cells to load around the camera can be set, from 1 × 1 to 9 × 9.
- *Smooth the seam between models*: where the selected statics meet, normals and tangents become the same, so the lighting has no visible edge. The original models are not changed.
- *Update skin tone*: the body gets the colour of the face tint, for the selected NPCs or for all of your own.
- Three more reports: load every cell (or interiors only), skin tone of face and body, item condition. All of them are in `forgekit-cli report` too.
- Map marker export, 22 exports in total.
- Settings are divided into pages. New: zoom, pan and rotation speed, invert horizontal, gizmo size, arrow key step, cell list follows the camera, keep hidden objects hidden on reload, how often the crash recovery copy is written, script editor colours.
- The world window remembers wireframe, wall backs, collision and animation between starts. The F1 help shows the keys you changed.

## 0.9.0-alpha.2

**New**
- Modern camera in the world window: hold the right button to look around and fly with WASD, Q and E; the wheel changes the speed and zooms to the point under the cursor; Alt+left orbits. It is the default; the Creation Kit controls are one click away in *Edit → Settings*. Gizmo keys W, E, R can be switched separately.
- Auto-calc: spell, scroll, enchantment, potion and ingredient costs and NPC health, magicka, stamina and skills are calculated as the Creation Kit does; stale numbers are shown on the record and can be recalculated for many records at once.
- Zone loot: what can be taken from all cells of an encounter zone and what it is worth.
- Batch actions (`-` in the world window): 21 actions on all selected objects at once, such as owner, enable parent, linked ref, script, flags, alignment and numbered EditorIDs. One undo step; objects an action does not fit are skipped and counted.
- Record flags of placed objects depend on what is placed, so doors, lights and trees show their own flags.
- Find and replace objects in the selection, the open cell, the whole world or the whole game (Ctrl+F in the world window). Matches are listed; a click opens their cell. A replace is one undo step.
- *Pick* menu in the world window: choose which kinds of objects the mouse can select.
- *Edit → Keys*: change the key of almost any command. Menus and hints show the new keys.
- Fixed: Ctrl+1, Ctrl+2 and Ctrl+H did not reach the navmesh tools, because the program took them first.
- Layers in the world window: hide or lock many objects at once. New objects can go to a chosen layer. Layers belong to the editor and are not written to the plugin.
- *Merge into one static*: selected statics become one model and one object, with their collision. The result can be taken apart again.
- *Check* menu with nine reports: missing models, icons and textures; errors in cells; all loaded plugins; stale bounds and texture lists, with one-click update; model sizes; load of the open cell; unused files in the mod archive; all locks; actors by encounter zone. Every table can be sorted, searched and copied, and a click leads to the record or the place.
- `forgekit-cli` can now do the work of a build script: plugin check, nine reports, NPC faces, distant land, `Seq`, BSA packing, exports and conversion to a light plugin. Run it without arguments for the list.
- “What drops” card on leveled lists, containers, outfits and NPCs: exact chances at any player level and a random example.

## 0.8.0-alpha.2

**New**
- Voice pane (Ctrl+6): every line with the voice files it needs, filters by NPC, voice and missing files, recording, loading, lip sync, `.fuz` packing. Lip sync and compression use the tools of the Creation Kit.
- Listening to sound records, lines and music (`.wav`, `.xwm`, `.fuz`).
- Text and exports (Ctrl+H): find and replace in all texts, 21 exports, translation tables that can be loaded back.
- *Record → Mod scripts*: compile many scripts at once, see where a script is used, rename a script together with records and sources.
- The voice pane explains what to do when it is empty and warns when a recording would replace the voice of another plugin.
- Auto-fill of script properties; where a quest alias is used.
- The dialogue graph can be viewed for a chosen speaker and quest stage: lines that cannot be said are dimmed, with the reason in the tooltip.

**Changed**
- The world window opens in an even white light that shows the textures in their own colors, as the Creation Kit does. The *A* key turns on the light, fog and lamps of the cell or weather.
- Draft voice files (`.wav`, `.xwm`, `.lip`) lying next to a finished `.fuz` are no longer packed into the archive.

**Fixed**
- In low or narrow panes the two parts of a pane no longer cover each other.
- Models with PBR materials (mods for Community Shaders) were almost white, most often when ForgeKit was started through Mod Organizer 2. PBR land textures no longer get a false highlight.

## 0.7.0-alpha.6 — first public version

**New**
- English interface. The language follows Windows and can be switched on the start screen, in *Edit → Settings* or with `--lang en|ru`.
- License files, a list of third-party libraries, a program icon and version information in the `.exe`.

**Fixed**
- Scenes showed “no topic set” although a topic was set: none of the 8,784 topics used by the game's scenes has a name of its own. The first line is shown instead, or the FormID if there are no lines.

**Included from earlier internal versions**
- 0.7: BSA packing, FaceGen, LOD for land, objects and trees; navmesh generation without gaps, cover rules measured on the game's own navmeshes; every cell of the game compared for composition (931,085 placed objects).
- 0.6: landscape, navmesh, regions, weather, sky, fog, grass, decals.
- 0.5: Cell View and world window, placing and editing objects.
- 0.4: model, animation and NPC preview with the game's shaders.
- 0.3: quests, dialogue, scenes, AI packages, Papyrus editor and compiler.
- 0.2: all record types, races, localized plugins, scripts on records.
- 0.1: items, NPCs, magic.
