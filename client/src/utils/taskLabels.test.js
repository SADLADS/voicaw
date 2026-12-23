import { describe, expect, it } from 'vitest';
import { labelNamed, labelsOf, nextLabelColor, sortLabels } from './taskLabels';
import { COLOR_SWATCHES } from './permissions';

const labels = [{ id: 3, name: 'design', color: COLOR_SWATCHES[0] }, { id: 1, name: 'Bug', color: COLOR_SWATCHES[2] }, { id: 2, name: 'Äpfel', color: 0x123456 }];

describe('task labels', () => {
  it('sorts by name, ignoring case and accents', () => {
    expect(sortLabels(labels).map((l) => l.id)).toEqual([2, 1, 3]);
  });

  it("finds a task's labels, skipping deleted ones", () => {
    const byId = new Map(labels.map((l) => [l.id, l]));
    expect(labelsOf({ label_ids: [3, 1, 99] }, byId).map((l) => l.name)).toEqual(['Bug', 'design']);
    expect(labelsOf({}, byId)).toEqual([]);
  });

  it('picks the first swatch not in use, as the server does', () => {
    expect(nextLabelColor([])).toBe(COLOR_SWATCHES[0]);
    expect(nextLabelColor(labels)).toBe(COLOR_SWATCHES[1]);
  });

  it('matches names whatever their case and spacing', () => {
    expect(labelNamed(labels, '  DESIGN ')?.id).toBe(3);
    expect(labelNamed(labels, 'des')).toBeNull();
  });
});
