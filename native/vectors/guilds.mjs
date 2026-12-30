// Today's guilds in the rail, for client/src/guilds: node native/vectors/guilds.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const app = await load(['utils/guildFolders', 'utils/guildDisplay']);
const named = (ids) => ids.map((id) => ({ id, name: `G${id}` }));
const guilds = [1, 2, 3, 4, 5, 6];
const folders = [{ id: 7, name: 'F', color: 1, guildIds: [2, 3] }, { id: 8, name: null, color: null, guildIds: [4, 5, 6] }];

const built = [
  [guilds, folders], [[1, 2, 3, 4], [{ id: 7, name: 'F', color: null, guildIds: [4, 2] }]],
  [[1, 2, 3], [{ id: 7, name: 'F', color: null, guildIds: [2, 42] }]], [[], folders], [[3, 1, 2], []],
].map(([ids, all]) => ({ guilds: ids, folders: all, rail: app.railLayout(app.buildRail(named(ids), all)) }));

const rows = [
  { key: 'g:1', type: 'guild', id: 1, top: 0, bottom: 48 }, { key: 'f:7', type: 'folder', id: 7, open: true, top: 56, bottom: 104 },
  { key: 'g:2', type: 'guild', id: 2, folderId: 7, top: 112, bottom: 160 }, { key: 'f:8', type: 'folder', id: 8, open: false, top: 168, bottom: 216 },
];
const landings = [false, true].flatMap((folder) => Array.from({ length: 76 }, (_, i) => i * 3 - 4)
  .map((y) => ({ y, folder, to: app.dropTarget(rows, y, { folder }) })));

const items = app.buildRail(named(guilds), folders);
const keys = [...guilds.map((id) => `g:${id}`), 'f:7', 'f:8'];
const drops = keys.flatMap((key) => {
  const others = keys.filter((other) => other !== key);
  const onto = key[0] === 'f' ? [] : [
    ...(key === 'g:1' ? [] : [{ type: 'combine', id: 1 }]), { type: 'into', id: 7 }, { type: 'into', id: 8 }, { type: 'into', id: 8, start: true },
  ];
  const beside = others.filter((other) => key[0] !== 'f' || other[0] === 'f' || other === 'g:1');
  return [{ type: 'end' }, ...onto, ...beside.flatMap((other) => [{ type: 'before', key: other }, { type: 'after', key: other }])]
    .map((to) => ({ key, to, after: ((next) => next && app.railLayout(next))(app.applyDrop(items, key, to, () => 99)) }));
});

const initials = ['Test Guild', 'voicaw', '  a  b c d ', '', 'Ünder über', '😀 b c', 'one\ttwo'].map((name) => [name, app.guildInitials(name)]);
const channel = (id, position, category_id, type = 'text') => ({ id, position, category_id, type, name: '', my_permissions: 1 });
const some = {
  id: 5, categories: [[20, 1], [21, 0], [22, 1]].map(([id, position]) => ({ id, position, name: '', my_permissions: 1 })),
  channels: [channel(1, 1, 20), channel(2, 0, 20, 'voice'), channel(3, 2, null, 'voice'), channel(4, 2, 99, 'doc'), channel(5, 0, 21, 'list')],
};
const layouts = [some, { ...some, channels: some.channels.slice(1) }, { ...some, channels: some.channels.slice(1, 3) }, { ...some, channels: [] }].map((guild) => {
  const { uncategorized, categories } = app.groupChannels(guild);
  return {
    guild, first: app.defaultChannel(guild)?.id ?? null,
    grouped: [[null, uncategorized.map((c) => c.id)], ...categories.map((c) => [c.id, c.channels.map((one) => one.id)])],
  };
});
writeFileSync(new URL('data/guilds.json', import.meta.url), `${JSON.stringify({ built, rows, landings, guilds, folders, drops, initials, layouts })}\n`);
