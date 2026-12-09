import { COLOR_SWATCHES, colorToHex } from './permissions';

// A list channel's labels (server/routes/guildTasks.js): names unique per list (whatever
// their case), colours RGB integers like roles'. Drawn as TaskLabel chips (TaskBits.jsx).

export const MAX_LABEL_NAME = 30;
export const MAX_LABELS_PER_BOARD = 50;
export const MAX_LABELS_PER_TASK = 10;

const compareNames = (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) || a.id - b.id;

// The labels by name, as the server lists them.
export function sortLabels(labels) {
  return [...labels].sort(compareNames);
}

// `task`'s labels (from the board's, by id), by name; ids the board no longer has are skipped.
export function labelsOf(task, labelsById) {
  return sortLabels((task.label_ids ?? []).map((id) => labelsById.get(id)).filter(Boolean));
}

// The colour a new label would get: the first swatch the list doesn't use yet (the server
// picks the same way when none is sent).
export function nextLabelColor(labels) {
  const used = new Set(labels.map((l) => l.color));
  return COLOR_SWATCHES.find((c) => !used.has(c)) ?? COLOR_SWATCHES[labels.length % COLOR_SWATCHES.length];
}

// The label with this name (any case), if the list has one.
export function labelNamed(labels, name) {
  const wanted = name.replace(/\s+/g, ' ').trim().toLocaleLowerCase();
  return labels.find((l) => l.name.toLocaleLowerCase() === wanted) ?? null;
}

// A chip's inline style: its colour as --task-label (tasks.css mixes it with the theme's).
export const labelStyle = (color) => ({ '--task-label': colorToHex(color) });
