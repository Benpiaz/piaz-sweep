# Interface design

Read this before changing how the app looks or behaves. The feeling to aim for is calm and trust: this is a
tool that deletes data, so clarity comes before beauty.

## Tokens

- Colours have roles, not hues. Text has four strengths made from one base colour. One blue accent marks
  actions and selection. Green, orange and red only ever mean safe, think first and dangerous.
- Every colour has a light and a dark value and follows the system unless the user chose otherwise.
- Spacing is in steps of 4: 8 inside a cluster, 16 between clusters, 24 and more between areas.
- Corners grow with the surface: 6 to 8 for buttons, 12 for cards, 16 for dialogs, fully round for pills.
- Larger and more raised surfaces have deeper shadows and stronger blur.
- One typeface, 13 px base size. Large titles are tracked tighter, small text slightly looser.
- Numbers use tabular figures, so they do not jump while they change.

## Patterns

- A translucent sidebar over the full height, solid content next to it. The toolbar floats over the content
  and shows its divider only when something is scrolled beneath it.
- Lists are either flat rows, or groups as cards whose header opens.
- One main action per screen, in the accent colour. The red delete button leads to a confirmation.
- Two or three exclusive choices: segmented control. On or off: switch. More: pop-up menu.
- What is selected lives in a floating bar at the bottom, visible only while something is selected.
- A locked item shows a lock instead of a checkbox and says why. Never just grey something out.
- In the space map, colour tells folders apart, or shows age when the user asks for it. Grey means protected.
  The outline marks the box that the bar below describes.

## Motion

- React on press, not on release: everything clickable shrinks slightly to 0.97.
- Motion has to answer "what for?": keep the sense of place, report a state, or soften a sudden change. What
  people do dozens of times a day (switching tabs, scrolling) barely moves. Keyboard actions do not animate.
- Ease out on entry, under 300 ms; dialogs and the floating bar up to 400 ms. Leaving is faster than entering.
- Nothing grows from zero: start at 0.96 and fade in. A folder opened on the map grows out of its box.
- Animate position, scale and opacity only.

## Accessibility

- Body text has a contrast of at least 4.5:1 in both appearances.
- Every control has a visible focus ring. Esc closes dialogs, tabs have shortcuts, the map works with arrow
  keys, Enter, Space and Backspace. The same data is available as a list.
- Colour is never the only signal: safe, think first and locked always come with a word or an icon.
- Honour reduced motion, reduced transparency and increased contrast.

## Words

- Short sentences, everyday words. Labels name what is inside ("Unused", "Largest files").
- Before deleting: how many items, how much space, what the consequence is. Afterwards: the space really gained.
- Errors say what happened and what to do next. No blame, no bare error codes.
- Relative time where age is the point; the exact date in a tooltip.

## Avoid

- A light translucent layer on top of another one.
- Transitions on "all", easing that starts slowly, bounce on things that are not dragged.
- More than one accent-coloured button on a screen.
- Decoration without meaning: rainbow gradients, glows, emoji.
- Rebuilding a whole list on every frame while scrolling.
