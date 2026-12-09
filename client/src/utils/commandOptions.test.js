import { describe, expect, it } from 'vitest';
import { channelTypeAllowed, channelsFor, commandEntries, groupCommandsByBot, searchCommands } from './commandOptions';

const bot = (id) => ({ id, name: `bot ${id}` });
const command = (id, name, botId, options) => ({ id, name, type: 1, description: name, bot: bot(botId), options });

describe('groupCommandsByBot', () => {
  it('makes one section per bot, bots in the order of their best match', () => {
    const entries = commandEntries([
      command('1', 'ping', 'b'),
      command('2', 'play', 'a'),
      command('3', 'pause', 'a'),
      command('4', 'poll', 'b'),
    ]);
    const sections = groupCommandsByBot(searchCommands(entries, 'p', Infinity));
    expect(sections.map((s) => s.bot.id)).toEqual(['b', 'a']);
    expect(sections.map((s) => s.entries.map((e) => e.name))).toEqual([['ping', 'poll'], ['play', 'pause']]);
  });

  it('keeps every match when there is no limit', () => {
    const many = Array.from({ length: 30 }, (_, i) => command(String(i), `cmd${i}`, 'a'));
    expect(searchCommands(commandEntries(many), 'cmd', Infinity)).toHaveLength(30);
  });

  it('keeps subcommands under their bot', () => {
    const admin = command('1', 'admin', 'a', [{ type: 1, name: 'ban', description: 'Ban' }, { type: 1, name: 'kick', description: 'Kick' }]);
    const sections = groupCommandsByBot(commandEntries([admin]));
    expect(sections).toHaveLength(1);
    expect(sections[0].entries.map((e) => e.name)).toEqual(['admin ban', 'admin kick']);
  });
});

describe('channelTypeAllowed', () => {
  const channels = [{ id: 1, type: 'text' }, { id: 2, type: 'voice' }, { id: 3, type: 'list' }, { id: 4, type: 'doc' }, { id: 5 }];
  it("offers text and voice channels by default, and list and document channels only when asked for", () => {
    expect(channelsFor({}, channels).map((c) => c.id)).toEqual([1, 2, 5]);
    expect(channelsFor({ channel_types: [1000] }, channels).map((c) => c.id)).toEqual([3]);
    expect(channelsFor({ channel_types: [0, 1000] }, channels).map((c) => c.id)).toEqual([1, 3, 5]);
    expect(channelTypeAllowed('doc', [0, 2, 11, 1000])).toBe(false);
    expect(channelsFor({ channel_types: [1001] }, channels).map((c) => c.id)).toEqual([4]);
    expect(channelsFor({ channel_types: [1000, 1001] }, channels).map((c) => c.id)).toEqual([3, 4]);
  });
});
