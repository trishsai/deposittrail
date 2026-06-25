# DepositTrail design system

The desktop app follows one visual reference, a 13.6 second film titled "Crypto Finance Dashboard UI" by Jk Mahbub. We measured it frame by frame and translated its roles into real features. No artwork, labels or logos from it are reused.

## What we measured

| Property | Reference | DepositTrail |
| --- | --- | --- |
| Backdrop | #CAC7C8 to #C3C4C9, soft diagonal | `--backdrop` |
| Main surface | #F2F3F6 top, #FDFDFD centre, #EEF1F7 lower left | `--frame` |
| Stage | white bloom top left, #C4C5CC shade right, #E1E0E3 middle | `--satin-*` over `--satin-base` |
| Shelf | #D6D6D8 with peach, gold and blue reflections from the cards above | `--shelf`, `.glow` |
| Dark controls | #414141, never pure black | `--graphite` |
| Type | grotesque display at 600 weight, light soft serif on card labels | Instrument Sans, Fraunces |
| Focus move | about 1.1 s, symmetric ease, 2 to 2.5 s hold | 560 ms, `cubic-bezier(.52,0,.08,1)`, started only by the user |
| Bars | left to right wave, about 1.2 s | 34 ms per column, 9 ms per line, 620 ms each |
| Gauge | counts for 1.1 s, then the badge appears | 1150 ms, only on load or period change |
| Rows | slide in one after another, about 120 ms apart | 45 ms stagger |

## Principles

1. **One object, not a page of cards.** A frame holds a sculpted stage, a shelf, a nested tile and a right column. The stage never unmounts. Moving between sections reshapes its curve.
2. **The S curve is the signature.** It shapes the stage and splits the D in the logo.
3. **Neutral until it means something.** Colour appears for a category the owner focused, or a status.
4. **Every figure is a door.** If it shows money it opens the rows behind it.
5. **Things open from where they are** and fold back to the same place.

## Shape

- `hero()` outline: notch under search, S curve, nested tile. `knobPanel()`: a panel with one corner scooped out for a round control. `squircle()`: everything else. Never use a plain `border-radius` box for a panel larger than 200 px.
- Radii: frame 56, stage 52, panel 40, tile 34, card 24, field 18, controls fully round. Nested radius is outer minus padding.
- A round dark button in a scooped corner always means "open the full view of this panel".

## Type

Display 40 to 56 px at -0.036em. Titles 22, section heads 18, body 14, labels 13, micro 12. Nothing below 11.5 px. Figures use tabular numerals, 600 weight, about -0.03em, with a little extra word spacing. Fraunces at weight 360 appears only on route cards, flank labels and category swatches. Sentence case everywhere. No all-caps labels.

## Colour

- Category colours avoid red and were chosen by search so that every pair stays apart for normal, protan and deutan vision (worst pair 8.8 light, 8.6 dark, OKLab ×100). A name is always next to a colour or shown on hover and focus. They appear as: selected dot, active chart marks, swatch cards, the `--cat` ambient tint on the stage, and the header of a drill-down. Set `stage.tint`; never recolour text.
- Status is always a pill or marker with an icon and words: matched (check), on the way (clock), unsure (broken line), overdue (brick), urgent (solid). It never reuses a category colour.
- Dark mode is the same object in low light: surfaces lift with lightness, dark controls become pearl.

## Motion

| Token | Use |
| --- | --- |
| `--d-press` 110 ms | press scale .965 |
| `--d-quick` 180 ms, `--arrive` | hover light, icon nudge |
| `--d-move` 340 ms, `--drawer` | indicators that glide |
| `--d-open` 520 to 560 ms | evidence surface, fan |
| `--d-camera` 760 ms | ambient colour |

- `openLayer(element, View, props, label)` is the only way to open detail. The surface grows from `element`, the deck recedes to 97.2 % and 38 % opacity, Escape or the veil folds it back, focus returns.
- Everything can be interrupted. Animate `transform` and `opacity`; the evidence skin is the single exception. No continuous blur, no looping decoration.
- Keyboard commands and tables do not animate. Numbers animate only when their data changes. Reduced motion keeps short fades and removes travel.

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
| Settings | | none, low shelf | Grouped fields | Backup | Categories, local AI, data and privacy |

Evidence surfaces: a satin lead panel (statement plus the object that was opened), exact arithmetic or fields beneath, a well panel with time on the right, "Look into it" under that, and one row of decisions at the bottom with a single dark action.

Investigations open inside the evidence surface in the right column, never as a full-page chat. They show steps as they run, records used as links, what is uncertain, and one proposed action that the owner must approve.

Tables: 44 px rows, 13 px labels, tabular figures right aligned, a sticky head that fades into the shelf, hairline `--line` rules, selected row as a pearl pill. Virtualised past 100 rows. A row opens its evidence surface from its own rectangle.

## Small windows

Below 1090 px of room the stage takes the full width and the right column becomes a second scene under it. Below 810 px of height the rail tightens. Nothing is scaled down.

## Copy

Say what happened and what to do. "Square sent $2,119.12. The bank has no record of it." Buttons name the action. No exclamation marks, no jargon without an explanation.
