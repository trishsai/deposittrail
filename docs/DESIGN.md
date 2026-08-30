# DepositTrail design system

The desktop app follows one visual reference, a 13.6 second film titled "Crypto Finance Dashboard UI" by Jk Mahbub. We measured it frame by frame and translated its roles into real features. No artwork, labels or logos from it are reused.

Two themes read the same object. **Tide** is the light one: sea glass and shell, deep lagoon controls, apricot as the one warm note. **Cold Front** is the dark one: near-black ink, with brushed ice-blue light rising from the shelf like weather coming in.

## What we measured

| Property | Reference | DepositTrail |
| --- | --- | --- |
| Backdrop | #CAC7C8 to #C3C4C9, soft diagonal | `--backdrop`, moved to a cool grey-green |
| Main surface | #F2F3F6 top, #FDFDFD centre, #EEF1F7 lower left | `--frame` |
| Stage | white bloom top left, #C4C5CC shade right, #E1E0E3 middle | `--satin-*` over `--satin-base` |
| Shelf | #D6D6D8 with peach, gold and blue reflections from the cards above | `--shelf`, `.cast`: peach, sage and sky |
| Dark controls | #414141, never pure black | `--graphite`, deep lagoon #14454F |
| Type | grotesque display at 600 weight, light soft serif on card labels | Instrument Sans, Fraunces |
| Focus move | about 1.1 s, symmetric ease, 2 to 2.5 s hold | 560 ms, `cubic-bezier(.52,0,.08,1)`, started only by the user |
| Bars | left to right wave, about 1.2 s | 34 ms per column, 9 ms per line, 620 ms each |
| Gauge | counts for 1.1 s, then the badge appears | 1150 ms, only on load or period change |
| Rows | slide in one after another, about 120 ms apart | 45 ms stagger |

## Principles

1. **One object, not a page of cards.** A frame holds a sculpted stage, a shelf, a nested tile and a right column. The stage never unmounts. Moving between sections reshapes its curve.
2. **The S curve is the signature.** It shapes the stage and splits the D in the logo.
3. **Colour means something.** The theme keeps to one family. Any other hue is a category the owner focused, or a status.
4. **Every figure is a door.** If it shows money it opens the rows behind it.
5. **Things open from where they are** and fold back to the same place.

## Shape

- `hero()` outline: notch under search, S curve, nested tile. `knobPanel()`: a panel with one corner scooped out for a round control. `squircle()`: everything else. Never use a plain `border-radius` box for a panel larger than 200 px.
- Radii: frame 56, stage 52, panel 40, tile 34, card 24, field 18, controls fully round. Nested radius is outer minus padding.
- A round dark button in a scooped corner always means "open the full view of this panel".

## Type

Seven sizes, each with one job, in `tokens.css`. Nothing on screen uses a size outside the list, apart from the business name in the rail and the figure inside the gauge.

| Token | Size | Job |
| --- | --- | --- |
| `--t-display` | 34 to 48 px, by window width | the sentence that opens a section |
| `--t-hero-figure` | 40 | one figure that is the point of a sheet or tile |
| `--t-big` | 28 | a lead figure, a sheet title |
| `--t-figure` | 22 | figures in a row |
| `--t-title` | 18 | panel titles |
| `--t-lead` | 15 | a lead sentence, a row's name |
| `--t-body`, `--t-label` | 13 | everything else |
| `--t-micro` | 12 | notes, axis words. Nothing is smaller |

There are four weights: 450 for text, 560 for controls, 600 for names, titles and figures, and 360 for Fraunces. Instrument Sans carries the interface. Figures use tabular numerals, about -0.03em. Fraunces appears only on cards that stand on the shelf and on category swatches. A month and its day never part at a line end (`together` in `format.ts`). Sentence case everywhere, no all-caps labels.

## Materials

- **Satin** (light) is a base in three steps with bands of light over it. Three weaves, `gold`, `iris` and `tide`, keep neighbouring cards apart.
- **Silk** (dark) is one brushed texture, rendered by `design/silk.py` in two exposures. Cards and rows are cut from the bright one, the shelf is the deep one, so they read as one lit cloth.
- `--hair` is the straight, inset hairline between rows. It is painted as a background, so it never bends round a rounded row, and it goes while the row is under the pointer.
- `.lbl`, `.well` and `.tile` hold text. Text never sits directly on silk unless it is `--on-mat`.

## Colour

**Roles.** Greys and blues do the work. `--graphite` is the one strong control colour and there is one of it per panel. Status is always a pill or marker with an icon and words: matched (check), on the way (clock), unsure (broken line), overdue (brick), urgent (solid). It never reuses a category colour, and category light never touches it.

**Category marks.** The eleven category colours avoid red and were chosen by search so that every pair stays apart for normal, protan and deutan vision (worst pair 8.8 light, 8.6 dark, OKLab ×100). A name is always beside a colour, or shown on hover and focus. The owner can change any of them.

**Category light.** When a category is in focus the window takes its light, and gives it back afterwards. It has to look like light changing on one object, so three rules hold it together:

1. Only hue and strength come from the category. Lightness is fixed by role in `light.css`. Every category therefore keeps the same contrast, and none looks louder than another.
2. The light is three hues. The first is the category, the second is its neighbour 38° round the wheel, the third is halfway from there to the theme's own blue. The colours always run into one another and never meet as two flat patches.
3. Warm categories travel to blue the way a sunset does, through coral and mauve. Straight across the wheel they would turn to mud. Dark gold reads as olive, so deep controls take a hue pulled toward bronze.

In the light theme the glow lies under the cards on the shelf. In the dark theme it is blended into the silk as colour only, so the brushed light and shade of the cloth stay exactly as they were. It follows a drill-down: the shelf, the chosen card, the rail marker, the chart marks and the head of the sheet carry it, everything else goes quiet. Equipment and Other are nearly grey, so their light lets more of the theme's blue through instead of greying the window.

To use it, wrap a surface in `ui/Fall.svelte` or set `data-lit` with `lightOf(color)`. Never recolour text.

## Depth on hover

Everything that can be pressed answers the pointer, by one recipe per kind of thing (`depth.css`, and `ui/Panel.svelte` for tiles).

| Class | For | What it does |
| --- | --- | --- |
| `.stand` | a card on the shelf | rises, edge catches light, throws a shadow |
| `.slab-row` | a satin row | lifts 1 px, edge catches light |
| `Panel lift` | a tile that opens something | lifts, the whole tile is the target |
| `.hov` | a row or cell in a list | a pearl surface comes up under it |
| `.key` | a button, pill, chip, round control | brighter face, a wider shadow |
| `.seeall`, underlined text | a quiet link | the line or the ink darkens |

It appears in about 110 ms and leaves in 220. It is off for touch. What is already chosen does not answer again.

## Forms

A field that cannot be used as typed is ringed in `--st-late` (`aria-invalid`), and one line under the form says what to change (`ui/Why.svelte`): "Type an amount such as 450.00.", "Choose Dec 18 or later." It shows while the owner types, not after a failed press. A button that cannot work yet is off. A value edited in place goes back to what it was, and a message says so.

## Motion

| Token | Use |
| --- | --- |
| `--d-press` 110 ms | press scale |
| `--d-quick` 180 ms, `--arrive` | hover light, icon nudge |
| `--d-move` 340 ms, `--drawer` | indicators that glide |
| `--d-open` 520 ms | evidence surface, fan |
| 620 ms | category light: colours glide, large surfaces cross-fade |
| 1200 ms | the change of theme |

- `openLayer(element, View, props, label)` is the only way to open detail. The surface grows from `element`, the deck recedes to 97.2 % and 38 % opacity, Escape or the veil folds it back, focus returns.
- **The change of theme** is a front crossing the window (`front.ts`). A band of brushed silk with a bright rim travels along a tilted, bending edge. It falls and leaves night above it, or lifts and leaves day below it. It uses a view transition, so it is one moving mask over two pictures. Pressing again mid-way starts from the theme on screen.
- Everything can be interrupted. Animate `transform` and `opacity`; the evidence skin is the single exception. No continuous blur, no looping decoration.
- Keyboard commands and tables do not animate. Numbers animate only when their data changes. Reduced motion keeps short fades and removes travel, and the theme cross-fades in 180 ms.

## Workspace compositions

Every workspace uses the same skeleton: statement top left, control panel top right, a **focal object** standing behind the shelf, the shelf, the nested tile, the right column. What changes is the focal object.

| Workspace | Statement answers | Focal object | Shelf | Nested tile | Right column |
| --- | --- | --- | --- | --- | --- |
| Overview | Is my money accounted for? | Money route fan | On the way, Unexplained, Card fee rate, Overdue to you, then gauge | Spending by category | Cash movement, available against due, review next |
| Money in | Which deposits are not explained? | Route fan for the selected route | Route list: filter pills, virtual rows, four-node mini route on each row | Learned rules | Unmatched transfers, exceptions |
| Fee X-ray | What do I really pay per $100? | Rate as a very large figure with a stack of translucent slabs, one per fee kind, height proportional to cost. Selecting a slab slides it out | Rate over time as fine bars, period pills | Contract against observed | New fee names, unusual increases, compare offers |
| Cash calendar | Can I cover what is coming? | Five to six week ribbons as standing cards, height is the week's obligations, a balance line crosses them. A collision week stands forward with a notched top edge | Balance path with low and expected band, day ticks, event marks | Assumptions | Scenario controls (three sliders, customer delay, cost rise, one-off), "Can we pay this?" |
| Receivables | Who owes me and who is late? | Aging fan: not due, 1 to 30, 31 to 60, 60 plus. Card height follows amount | Invoice rows with customer pattern marks | Promises to pay | Customer detail, reminder draft editor |
| Money out | What should I check before I pay? | Category swatch fan. Selecting one tints the workspace | Bill rows with state and due date | Credits still owed to me | Findings: duplicates, pack size price rises, surcharges, three-way differences |
| Subscriptions | What renews next and what went up? | Commitment timeline: a horizontal track with standing tokens at each expected charge | Series rows with twelve small bars and one-tap known, needed, cancel, investigate | Monthly committed total | Increases, trials that became paid |
| Disputes | Is each case ready to send? | The packet: overlapping document sheets, present ones solid, missing ones dashed outlines | Evidence checklist with source or "missing" | Deadline countdown in words | Case list, export packet |
| Records | What has been imported and can I trust it? | Drop tray with recent files as standing sheets | File rows: accepted, needs review, rejected | Templates | Guided import steps |
| Settings | Where are my records? | What is stored, as standing files | One subject at a time. Appearance shows three pictures of the window, one per theme | Backup | Categories, local AI, data and privacy |

Evidence surfaces: a satin lead panel (statement plus the object that was opened), exact arithmetic or fields beneath, a well panel with time on the right, "Look into it" under that, and one row of decisions at the bottom with a single dark action.

Investigations open inside the evidence surface in the right column, never as a full-page chat. They show steps as they run, records used as links, what is uncertain, and one proposed action that the owner must approve.

Tables: 44 px rows, 13 px labels, tabular figures right aligned, a sticky head that fades into the shelf, hairline `--line` rules, selected row as a pearl pill. Virtualised past 100 rows. A row opens its evidence surface from its own rectangle.

## Small windows

The smallest window is 980 by 640. Below 1090 px of room the stage takes the full width and the right column becomes a second scene under it, in two columns. Below 810 px of height the rail tightens. Nothing is scaled down.

## Loading

Panels that share a column wait for each other's answers (`settled` on a query), so none is pushed down by a later one. A figure that is refreshed keeps its last value until the new one arrives. All styles are in one file that is read at start, so a section never paints before its own rules.

## Copy

Say what happened and what to do. "Square sent $2,119.12. The bank has no record of it." Buttons name the action. No exclamation marks, no jargon without an explanation.
