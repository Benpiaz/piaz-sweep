// The layout of the space map: areas match sizes, nothing overlaps, nothing leaves its parent.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { test } from 'node:test';

const { squarify, colourGroups, layoutMap, boxAt } = createRequire(import.meta.url)('../ui/treemap.js');
const near = (a, b, tolerance, what) => assert.ok(Math.abs(a - b) <= tolerance, `${what}: ${a} is not ${b}`);
const node = (size, kids = []) => ({ size, kids });

test('areas are proportional to sizes and fill the rectangle', () => {
  const sizes = [6, 6, 4, 3, 2, 2, 1].map(size => ({ size }));
  const rects = squarify(sizes, 10, 20, 600, 400);
  rects.forEach(([x, y, w, h], i) => {
    near(w * h, sizes[i].size / 24 * 240000, 1e-6, `area ${i}`);
    assert.ok(x >= 10 - 1e-9 && y >= 20 - 1e-9 && x + w <= 610 + 1e-9 && y + h <= 420 + 1e-9, `box ${i} is inside`);
    assert.ok(Math.max(w / h, h / w) < 4, `box ${i} is not a sliver`);
  });
  for (let i = 0; i < rects.length; i++) {
    for (let j = 0; j < i; j++) {
      const [a, b, c, d] = rects[i], [x, y, w, h] = rects[j];
      const over = Math.min(a + c, x + w) - Math.max(a, x), down = Math.min(b + d, y + h) - Math.max(b, y);
      assert.ok(over < 1e-6 || down < 1e-6, `boxes ${i} and ${j} overlap`);
    }
  }
});

test('empty and zero-sized input is harmless', () => {
  assert.deepEqual(squarify([], 0, 0, 100, 100), []);
  assert.equal(squarify([{ size: 5 }, { size: 0 }, { size: 0 }], 0, 0, 100, 100).length, 3);
  assert.deepEqual(layoutMap(node(0), 300, 200), []);
  assert.deepEqual(layoutMap(node(10, [node(10)]), 0, 0), []);
});

test('children stay inside their parent and inherit its colour', () => {
  const root = node(100, [node(60, [node(30, [node(20), node(10)]), node(25)]), node(30), node(5)]);
  const boxes = layoutMap(root, 900, 600);
  assert.equal(boxes.length, 7);
  for (const b of boxes) {
    if (!b.parent) continue;
    const p = b.parent;
    assert.ok(b.x >= p.x && b.y >= p.y && b.x + b.w <= p.x + p.w + 1e-9 && b.y + b.h <= p.y + p.h + 1e-9);
    if (p.hue >= 0) assert.equal(b.hue, p.hue);
  }
});

test('one dominant folder is split into several colours', () => {
  const users = node(80, [node(40, [node(25), node(15)]), node(25), node(15)]), other = node(20);
  const groups = colourGroups(node(100, [users, other]));
  assert.ok(!groups.has(users), 'the dominant folder has no colour of its own');
  assert.ok(groups.has(other) && groups.size >= 4);
  assert.deepEqual([...groups.values()], [...groups.keys()].map((_, i) => i));
});

test('what is too small to list keeps its share of the area', () => {
  const [only] = layoutMap(node(100, [node(50)]), 400, 400);
  near(only.w * only.h, 80000, 1, 'half of the area');
});

test('the innermost box is found under the pointer', () => {
  const inner = node(80), root = node(100, [node(80, [inner]), node(20)]);
  const boxes = layoutMap(root, 800, 600), b = boxes.find(x => x.node === inner);
  assert.equal(boxAt(boxes, b.x + b.w / 2, b.y + b.h / 2), b);
  assert.equal(boxAt(boxes, -1, 5), null);
});
