# Design rubric (v0)

Use this for every screen change, whoever reviews it (an agent or a person). Review from the
gallery (`hallway-cli shots && hallway-cli gallery`) or a live `ui.render`, at all
three sizes (60×24, 120×32, 200×50), on all personas. List every finding with a **severity**
(blocker, major, minor) and a **location** (persona, state, region). If two screens being
compared show different states, mark the comparison **INVALID** and capture them again.

## 1. Orientation
- Can you tell which conversation is open, and where focus is, without colour? (`›` marks the
  open row; a focused pane's border is highlighted.)
- Do the title and subtitle say what this conversation is: a channel and its team, or a person
  and their status?

## 2. What needs me
- Is unread visible without colour? (`•` for unread rows, a number for mentions.)
- Are mentions of me marked in the timeline? (`▎` gutter.)
- Does a collapsed section still say it holds something unread?
- Does the "New" line sit before the first unread message and never stack with a day rule?

## 3. Density and rhythm
- Does a run of messages by one author read as one block?
- Are there rules that double up, or blank lines that do no work?
- Does a 120-channel organisation stay scannable? (Team sections; no repeated team names.)

## 4. Keyboard flow
- Can every journey be done by keys alone? Are journeys within budget
  (`hallway-cli metrics`)?
- Does the hint bar show the keys that work in the focused pane, and only those?
- Is there any focus trap (a pane you cannot leave by keys)?

## 5. States
- Empty, loading, failed and unavailable states: does each say what happened and what to do, in
  plain words? Nothing pretends to work (AGENTS.md rule 15).
- Does a failed send stay visible as failed, with the reason?

## 6. Text
- Do long names, right-to-left text and emoji truncate or wrap without breaking the layout?
  (`rtl-long-names`.) Is cut text marked with "…", and is the time kept in preference to names?
- Is the wording ours (not copied from another product) and short (docs/feature-names.md)?

## 7. Accessibility
- Is no signal colour-only? Do the theme tokens give 4.5:1 for text and 3:1 for controls?
  (Automated once the egui theme exists; ANSI colours follow the terminal's theme.)
