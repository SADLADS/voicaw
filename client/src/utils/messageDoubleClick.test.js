// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { getMessageDoubleClick, setMessageDoubleClick } from './messageDoubleClick';

describe('double-click on a message', () => {
  it('does nothing by default; a choice is kept on this device, and nonsense falls back', () => {
    expect(getMessageDoubleClick()).toEqual({ action: 'none', emoji: '👍' });

    setMessageDoubleClick({ action: 'react', emoji: '<:party:42>' });
    expect(getMessageDoubleClick()).toEqual({ action: 'react', emoji: '<:party:42>' });
    expect(JSON.parse(localStorage.getItem('messageDoubleClick'))).toEqual({ action: 'react', emoji: '<:party:42>' });

    setMessageDoubleClick({ action: 'reply' });
    expect(getMessageDoubleClick()).toEqual({ action: 'reply', emoji: '<:party:42>' });

    setMessageDoubleClick({ action: 'explode', emoji: '' });
    expect(getMessageDoubleClick()).toEqual({ action: 'none', emoji: '👍' });
    expect(localStorage.getItem('messageDoubleClick')).toBeNull();
  });
});
