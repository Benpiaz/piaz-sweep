'use strict';
// Layout of the space map: nested boxes whose area is the space they take. No drawing and no DOM here.

const MAP_HEAD = 17, MAP_PAD = 3;

/**
 * Places `items` (largest first, with a `size`) in a rectangle, as close to squares as possible.
 * Returns one [x, y, w, h] per item. (Bruls, Huizing, van Wijk: Squarified Treemaps.)
 */
function squarify(items, x, y, w, h) {
  const out = [];
  let left = items.reduce((a, i) => a + i.size, 0);
  let i = 0;
  while (i < items.length && left > 0 && w > 0 && h > 0) {
    const side = Math.min(w, h), scale = w * h / left;
    // Add items to the row while that makes its worst box less elongated.
    let sum = 0, worst = Infinity, end = i;
    while (end < items.length) {
      const next = sum + items[end].size * scale;
      if (!(next > 0)) break;
      const big = items[i].size * scale, small = items[end].size * scale;
      const ratio = Math.max(side * side * big / (next * next), next * next / (side * side * small));
      if (ratio > worst) break;
      worst = ratio;
      sum = next;
      end++;
    }
    if (end === i) break;
    const thick = sum / side;
    let at = 0;
    for (; i < end; i++) {
      const len = items[i].size * scale / thick;
      out.push(w >= h ? [x, y + at, thick, len] : [x + at, y, len, thick]);
      at += len;
      left -= items[i].size;
    }
    if (w >= h) { x += thick; w -= thick; } else { y += thick; h -= thick; }
  }
  while (out.length < items.length) out.push([x, y, 0, 0]);
  return out;
}

/**
 * Picks the folders that get a colour of their own: starts with the top level and keeps splitting the
 * largest one, so a drive that is mostly "Users" does not end up in a single colour.
 */
function colourGroups(root, count = 9) {
  let groups = root.kids.filter(k => k.size > 0);
  while (groups.length && groups.length < count) {
    const big = groups.reduce((a, b) => b.size > a.size ? b : a);
    if (big.size < root.size * 0.22 || !big.kids.length) break;
    groups = [...groups.filter(g => g !== big), ...big.kids.filter(k => k.size > 0)];
  }
  groups.sort((a, b) => b.size - a.size);
  return new Map(groups.map((g, i) => [g, i]));
}

/**
 * All boxes of a map, parents before children: { node, x, y, w, h, depth, hue, parent, head }.
 * `hue` is the number of the box's colour group, or -1 for a folder that was split into groups.
 */
function layoutMap(root, w, h) {
  const boxes = [], colours = colourGroups(root);
  const place = (node, depth, hue, parent, x, y, w, h) => {
    // What is too small to be listed still takes its share: it stays visible as empty parent background.
    const kids = node.kids.filter(k => k.size > 0);
    const rest = node.size - kids.reduce((a, k) => a + k.size, 0);
    const rects = squarify(rest > 0 ? [...kids, { size: rest }] : kids, x, y, w, h);
    kids.forEach((kid, i) => {
      const [bx, by, bw, bh] = rects[i];
      if (bw < 2 || bh < 2) return;
      const box = { node: kid, x: bx, y: by, w: bw, h: bh, depth, hue: hue >= 0 ? hue : colours.get(kid) ?? -1, parent, head: 0 };
      boxes.push(box);
      if (!kid.kids.length || bw < 26 || bh < 26) return;
      box.head = bw >= 44 && bh >= 40 ? MAP_HEAD : 0;
      const pad = MAP_PAD, inner = box.head || pad;
      place(kid, depth + 1, box.hue, box, bx + pad, by + inner, bw - 2 * pad, bh - inner - pad);
    });
  };
  place(root, 0, -1, null, 0, 0, w, h);
  return boxes;
}

/** The innermost box at a point. */
function boxAt(boxes, x, y) {
  for (let i = boxes.length - 1; i >= 0; i--) {
    const b = boxes[i];
    if (x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h) return b;
  }
  return null;
}

if (typeof module !== 'undefined') module.exports = { squarify, colourGroups, layoutMap, boxAt };
