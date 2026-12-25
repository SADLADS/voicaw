// Today's permissions, for client/src/permissions.rs: node native/vectors/permissions.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const app = await load(['utils/permissions']);
const roles = [
  { id: 1, position: 3, color: null }, { id: 2, position: 2, color: 0x00ff7f }, { id: 3, position: 1, color: 0 }, { id: 4, position: 0, color: 0xffffff, is_everyone: true },
];
const members = [[], [1], [3, 2], [3], [1, 2, 3, 4], [9]].map((ids) => ({
  ids, roles: app.memberRoles(roles, ids).map(({ id }) => id), color: app.memberColor(roles, ids), rank: app.memberRank({ owner: 7, roles }, 8, ids),
}));
const some = [{ target_type: 'role', target_id: 1, allow: 1, deny: 2 }, { target_type: 'user', target_id: 1, allow: 0, deny: 4 }];
const empty = { target_type: 'role', target_id: 5, allow: 0, deny: 0 };
const overrides = [[some, [...some].reverse()], [some, [...some, empty]], [some, some.slice(1)], [some, [some[0], { ...some[1], target_type: 'role' }]], [[], [empty]]]
  .map(([a, b]) => ({ a, b, same: app.sameOverrides(a, b) }));
const threads = [0, 2, app.PERMISSIONS.SEND_MESSAGES_IN_THREADS, app.DEFAULT_EVERYONE_PERMISSIONS].map((from) => [from, app.threadPermissions(from)]);
writeFileSync(new URL('data/permissions.json', import.meta.url), `${JSON.stringify({
  bits: app.PERMISSIONS, everyone: app.DEFAULT_EVERYONE_PERMISSIONS, groups: app.PERMISSION_GROUPS, swatches: app.COLOR_SWATCHES,
  channels: Object.fromEntries(['text', 'voice', 'list', 'doc', 'category'].map((type) => [type, app.channelPermissionItems(type)])),
  roles, members, overrides, threads,
})}\n`);
