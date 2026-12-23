import React, { forwardRef, useContext, useEffect, useImperativeHandle, useRef } from 'react';
import { EditorState, Plugin, TextSelection } from 'prosemirror-state';
import { Decoration, DecorationSet, EditorView } from 'prosemirror-view';
import { keymap } from 'prosemirror-keymap';
import { baseKeymap, splitBlock } from 'prosemirror-commands';
import { closeHistory, history, redo, undo } from 'prosemirror-history';
import { DOMSerializer, Fragment, Slice } from 'prosemirror-model';
import 'prosemirror-view/style/prosemirror.css';
import { OBJECT_CHAR, deleteWord, docToText, schema, sliceToText, textBeforeCaret, textToDoc, textToSlice, typedTimestamps } from './messageDoc';
import { formatTimestamp, onClockTick } from '../utils/timestamps';
import { markdownPreview } from './markdownPreview';
import { registerEditor } from './editorRegistry';
import { userLocale } from '../utils/locale';
import { spellcheckPlugin } from '../spellcheck/spellcheckPlugin';
import { ChannelMentionContext } from '../contexts';
import { cleanPastedLinks } from '../services/linkRules';


// Deleting a word: Ctrl on Windows, Linux and Android, Alt (Option) on macOS and iOS.
const WORD_MOD = typeof navigator !== 'undefined' && /Mac|iP(hone|[ao]d)/.test(navigator.platform) ? 'Alt' : 'Ctrl';
const WORD_KEYS = { [`${WORD_MOD}-Backspace`]: deleteWord(-1), [`${WORD_MOD}-Delete`]: deleteWord(1) };

// The message box: a small ProseMirror editor whose value is message text (see messageDoc),
// with draft attachments as chips, custom emoji as images and mentions as `@name` inline.
// Markdown is shown as it will look, markers kept (markdownPreview).
//
// Props are read when needed, so they can change freely:
// - onChange({ text, beforeCaret, docChanged }) after every edit or cursor move.
// - onKeyDown(event): runs first; preventDefault() to handle a key yourself.
// - submitOnEnter + onSubmit(): Enter sends (Shift+Enter is a new line). Otherwise Enter is a
//   new line (mobile).
// - maxLength: edits that would make the text longer are refused.
// - onPasteFiles(files): pasted files. Dropped files are left to the page (Composer).
// - mentionNames ({ id: username }) and mentionRoles ({ id: { name, color } }): who `<@id>` and
//   `<@&id>` in initial or pasted text are (`<#id>` channels come from ChannelMentionContext).
// - onFocus / onBlur, placeholder, id, ariaLabel, className, initialText, autoFocus.
//
// The ref gives: focus(), blur(), isComposing(), getText(), setText(text), clear(), insertText(text,
// { focus }), insertAttachments([{ id, name }]), insertCustomEmoji({ id, name, url }),
// replaceBeforeCaret(count, text, { focus }), replaceBeforeCaretWithCustomEmoji(count, emoji),
// replaceBeforeCaretWithMention(count, { id, name }), replaceBeforeCaretWithRoleMention(count,
// { id, name, color }), replaceBeforeCaretWithChannelMention(count, { id, name }),
// insertTimestamp({ unix, style }), replaceBeforeCaretWithTimestamp(count, { unix, style }),
// removeAttachment(id), and element.
// Timestamps (`<t:unix:style>`) show as they will read, whether typed, pasted or inserted.
// The document's markdown as decorations: a class on each styled line, and on each styled
// stretch of text (see markdownPreview; chips and custom emoji count as one character, as they
// take one position).
function previewLines(doc) {
  const paragraphs = [];
  doc.forEach((paragraph, offset) => paragraphs.push({ paragraph, offset }));
  const lines = markdownPreview(paragraphs.map(({ paragraph }) =>
    paragraph.textBetween(0, paragraph.content.size, undefined, () => OBJECT_CHAR)));
  return { paragraphs, lines };
}

function markdownDecorations(doc) {
  const { paragraphs, lines } = previewLines(doc);
  const decorations = [];
  lines.forEach(({ block, spans }, i) => {
    const { paragraph, offset } = paragraphs[i];
    if (block) decorations.push(Decoration.node(offset, offset + paragraph.nodeSize, { class: block }));
    for (const span of spans) {
      if (span.to > span.from) decorations.push(Decoration.inline(offset + 1 + span.from, offset + 1 + span.to, { class: span.className }));
    }
  });
  return DecorationSet.create(doc, decorations);
}

// Where the markdown is code (code blocks and `code`), which spellcheck leaves alone.
function codeRanges(doc) {
  const { paragraphs, lines } = previewLines(doc);
  const ranges = [];
  lines.forEach(({ block, spans }, i) => {
    const { paragraph, offset } = paragraphs[i];
    if (block?.startsWith('md-code-block')) ranges.push([offset, offset + paragraph.nodeSize]);
    for (const span of spans) {
      if (span.className === 'md-code') ranges.push([offset + 1 + span.from, offset + 1 + span.to]);
    }
  });
  return ranges;
}

// A timestamp in the box: the schema's chip, its words kept up to date for a relative one.
function timestampView(node) {
  const dom = DOMSerializer.renderSpec(document, schema.nodes.timestamp.spec.toDOM(node)).dom;
  const stop = node.attrs.style === 'R'
    ? onClockTick(() => { dom.textContent = formatTimestamp(node.attrs.unix, 'R'); })
    : null;
  return { dom, ignoreMutation: () => true, destroy: () => stop?.() };
}

const MessageEditor = forwardRef(function MessageEditor(props, ref) {
  const mountRef = useRef(null);
  const viewRef = useRef(null);
  const propsRef = useRef(props);
  propsRef.current = props;
  const channelsRef = useRef(null);
  channelsRef.current = useContext(ChannelMentionContext)?.channels;
  // How text becomes the document: mentions get the names given.
  const parseOptions = () => ({
    resolveMention: (id) => propsRef.current.mentionNames?.[id],
    resolveRole: (id) => propsRef.current.mentionRoles?.[id],
    resolveChannel: (id) => channelsRef.current?.[id],
  });

  useEffect(() => {
    const current = () => propsRef.current;

    const enter = (state, dispatch) => {
      if (current().submitOnEnter) {
        current().onSubmit?.();
        return true;
      }
      return splitBlock(state, dispatch);
    };

    const lengthLimit = new Plugin({
      filterTransaction(tr, state) {
        const max = current().maxLength;
        if (!max || !tr.docChanged || tr.getMeta('ignoreLength')) return true;
        const next = docToText(tr.doc).length;
        return next <= max || next <= docToText(state.doc).length;
      },
    });

    const isEmpty = (state) => state.doc.childCount === 1 && state.doc.firstChild.content.size === 0;
    const emptyState = new Plugin({
      props: {
        // `lang`: what's typed is in the user's language, so the browser spellchecks in it
        // (when it's the browser's checker, not ours: spellcheckPlugin).
        attributes: (state) => ({ class: `message-editor${isEmpty(state) ? ' is-empty' : ''}`, lang: userLocale() }),
        // The placeholder, shown on the empty first line (see dms.css).
        decorations: (state) => (isEmpty(state) && current().placeholder
          ? DecorationSet.create(state.doc, [
            Decoration.node(0, state.doc.firstChild.nodeSize, { 'data-placeholder': current().placeholder }),
          ])
          : null),
      },
    });

    // A timestamp typed out in full (its closing `>`, or pasted along with other text) becomes
    // one, shown as it will read (like a mention picked from the list).
    const timestamps = new Plugin({
      appendTransaction(trs, _, state) {
        if (!trs.some((tr) => tr.docChanged && !tr.getMeta('composition'))) return null;
        const found = typedTimestamps(state.doc);
        if (!found.length) return null;
        const tr = state.tr;
        for (const { from, to, unix, style } of found.reverse()) {
          tr.replaceWith(from, to, schema.nodes.timestamp.create({ unix, style }));
        }
        return tr.setMeta('ignoreLength', true);
      },
    });

    const markdown = new Plugin({
      state: {
        init: (_, state) => markdownDecorations(state.doc),
        apply: (tr, old) => (tr.docChanged ? markdownDecorations(tr.doc) : old),
      },
      props: {
        decorations(state) {
          return this.getState(state);
        },
      },
    });

    // A keyboard's link waiting to be cleaned (handleTextInput): swapped only if the text is
    // still where it went in.
    let pendingClean = null;
    const applyPendingClean = (v) => {
      const pending = pendingClean;
      pendingClean = null;
      if (!pending || v.isDestroyed || v.composing) return;
      const { start, text, cleaned } = pending;
      const end = start + text.length;
      if (end > v.state.doc.content.size || v.state.doc.textBetween(start, end) !== text) return;
      v.dispatch(closeHistory(v.state.tr).insertText(cleaned, start, end).scrollIntoView());
    };

    const view = new EditorView(mountRef.current, {
      state: EditorState.create({
        doc: textToDoc(current().initialText, parseOptions()),
        // With initial text (editing a message), the cursor starts at the end.
        selection: TextSelection.atEnd(textToDoc(current().initialText, parseOptions())),
        plugins: [
          history(),
          keymap({ Enter: enter, 'Shift-Enter': splitBlock, 'Mod-z': undo, 'Mod-y': redo, 'Shift-Mod-z': redo }),
          keymap(WORD_KEYS),
          keymap(baseKeymap),
          lengthLimit,
          emptyState,
          timestamps,
          markdown,
          spellcheckPlugin({ skipRanges: codeRanges }),
        ],
      }),
      nodeViews: { timestamp: timestampView },
      // Copied and cut as message text, which handlePaste reads back.
      clipboardTextSerializer: sliceToText,
      handleKeyDown(v, event) {
        if (event.isComposing) return false;
        current().onKeyDown?.(event);
        return event.defaultPrevented;
      },
      handlePaste(v, event) {
        const files = Array.from(event.clipboardData?.files || []);
        if (files.length > 0) {
          current().onPasteFiles?.(files);
          return true;
        }
        // Always plain text: formatting from elsewhere means nothing in a message.
        const text = event.clipboardData?.getData('text/plain');
        if (!text) return true;
        const pasted = text.replace(/\r\n?/g, '\n');
        const from = v.state.selection.from;
        const tr = v.state.tr.replaceSelection(textToSlice(pasted, parseOptions())).scrollIntoView();
        v.dispatch(tr);
        // Links without their tracking (Settings → Privacy, off by default): swapped in as an
        // undo step of its own, so Ctrl+Z gives the link back as it was pasted.
        const cleaned = cleanPastedLinks(pasted);
        if (cleaned !== pasted) {
          const start = tr.mapping.map(from, -1);
          const swap = closeHistory(v.state.tr);
          swap.setSelection(TextSelection.create(swap.doc, start, v.state.selection.from));
          v.dispatch(swap.replaceSelection(textToSlice(cleaned, parseOptions())).scrollIntoView());
        }
        return true;
      },
      // Text a keyboard puts in whole (Android keyboards' clipboard suggestion, which fires no
      // paste event; also a word committed at once): links in it lose their tracking too, as
      // its own undo step, once any composition is over (changing the text mid-composition
      // confuses the keyboard).
      handleTextInput(v, from, to, text, deflt) {
        if (text.length < 8 || !text.includes('.')) return false;
        const cleaned = cleanPastedLinks(text);
        if (cleaned === text) return false;
        v.dispatch(deflt());
        pendingClean = { start: from, text, cleaned };
        if (!v.composing) applyPendingClean(v);
        return true;
      },
      handleDrop(v, event) {
        // Files are attached by the page around the editor.
        return Array.from(event.dataTransfer?.types || []).includes('Files');
      },
      handleDOMEvents: {
        focus: () => { current().onFocus?.(); return false; },
        blur: () => { current().onBlur?.(); return false; },
        // After ProseMirror has read the composition's last change.
        compositionend: (v) => { if (pendingClean) setTimeout(() => applyPendingClean(v)); return false; },
      },
      dispatchTransaction(tr) {
        const state = view.state.apply(tr);
        view.updateState(state);
        if (tr.docChanged || tr.selectionSet) {
          current().onChange?.({
            text: docToText(state.doc),
            beforeCaret: textBeforeCaret(state),
            docChanged: tr.docChanged,
          });
        }
      },
    });
    viewRef.current = view;
    registerEditor(view.dom, handleRef.current);
    if (current().autoFocus) view.focus();

    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, []);

  // Attributes that can change: set straight on the editable element.
  useEffect(() => {
    const dom = viewRef.current?.dom;
    if (!dom) return;
    const attrs = {
      id: props.id,
      role: 'textbox',
      'aria-multiline': 'true',
      'aria-label': props.ariaLabel,
      'aria-placeholder': props.placeholder,
    };
    for (const [name, value] of Object.entries(attrs)) {
      if (value == null) dom.removeAttribute(name);
      else dom.setAttribute(name, value);
    }
    // Redraw the placeholder with the new text.
    const view = viewRef.current;
    view.dispatch(view.state.tr.setMeta('placeholder', props.placeholder));
  }, [props.id, props.ariaLabel, props.placeholder]);

  const handleRef = useRef(null);
  if (!handleRef.current) handleRef.current = (() => {
    const view = () => viewRef.current;
    const run = (build, { focus = true } = {}) => {
      const v = view();
      if (!v) return;
      const tr = build(v.state.tr, v.state);
      if (tr) v.dispatch(tr.scrollIntoView());
      if (focus) v.focus();
    };
    const handle = {
      get element() {
        return view()?.dom ?? null;
      },
      focus: () => view()?.focus(),
      // Mid-composition (IME, some phone keyboards): the text isn't final yet.
      isComposing: () => Boolean(view()?.composing),
      blur: () => view()?.dom.blur(),
      getText: () => (view() ? docToText(view().state.doc) : ''),
      setText(text) {
        run((tr, state) => {
          tr.replaceWith(0, state.doc.content.size, textToDoc(text, parseOptions()).content).setMeta('ignoreLength', true);
          return tr.setSelection(TextSelection.atEnd(tr.doc));
        }, { focus: false });
      },
      clear() {
        handle.setText('');
      },
      insertText(text, options) {
        run((tr) => (text.includes('\n') ? tr.replaceSelection(textToSlice(text, parseOptions())) : tr.insertText(text)), options);
      },
      // Chips, separated by spaces; they may take the text over the length limit (Composer
      // checks the final length on send).
      insertAttachments(attachments, options) {
        const nodes = [];
        attachments.forEach((a, i) => {
          if (i > 0) nodes.push(schema.text(' '));
          nodes.push(schema.nodes.attachment.create({ id: a.id, name: a.name }));
        });
        run((tr) => tr.replaceSelection(new Slice(Fragment.from(nodes), 0, 0)).setMeta('ignoreLength', true), options);
      },
      insertCustomEmoji(emoji, options) {
        run((tr) => tr.replaceSelectionWith(schema.nodes.customEmoji.create(emoji), false), options);
      },
      // Replaces the `count` characters before the cursor (a ":blob" or ":blob:" being
      // completed) with a custom emoji ({ id, name, url }) and a space.
      replaceBeforeCaretWithCustomEmoji(count, emoji, options) {
        run((tr, state) => {
          const { from } = state.selection;
          const start = Math.max(from - count, state.selection.$from.start());
          const nodes = Fragment.from([schema.nodes.customEmoji.create(emoji), schema.text(' ')]);
          return tr.replaceWith(start, from, nodes);
        }, options);
      },
      // Replaces the `count` characters before the cursor (an "@na" being completed) with a
      // mention ({ id, name }) and a space.
      replaceBeforeCaretWithMention(count, person, options) {
        run((tr, state) => {
          const { from } = state.selection;
          const start = Math.max(from - count, state.selection.$from.start());
          const nodes = Fragment.from([schema.nodes.mention.create({ id: String(person.id), name: person.name }), schema.text(' ')]);
          return tr.replaceWith(start, from, nodes);
        }, options);
      },
      // The same for a role ({ id, name, color }).
      replaceBeforeCaretWithRoleMention(count, role, options) {
        run((tr, state) => {
          const { from } = state.selection;
          const start = Math.max(from - count, state.selection.$from.start());
          const node = schema.nodes.roleMention.create({ id: String(role.id), name: role.name, color: role.color ?? null });
          return tr.replaceWith(start, from, Fragment.from([node, schema.text(' ')]));
        }, options);
      },
      // The same for a channel ({ id, name }).
      replaceBeforeCaretWithChannelMention(count, channel, options) {
        run((tr, state) => {
          const { from } = state.selection;
          const start = Math.max(from - count, state.selection.$from.start());
          const node = schema.nodes.channelMention.create({ id: String(channel.id), name: channel.name });
          return tr.replaceWith(start, from, Fragment.from([node, schema.text(' ')]));
        }, options);
      },
      // A timestamp ({ unix, style }) where the cursor is, and a space.
      insertTimestamp(timestamp, options) {
        run((tr) => {
          const node = schema.nodes.timestamp.create({ unix: String(timestamp.unix), style: timestamp.style ?? '' });
          return tr.replaceSelection(new Slice(Fragment.from([node, schema.text(' ')]), 0, 0));
        }, options);
      },
      // Replaces the `count` characters before the cursor (an "@time tomorrow 8pm") with a
      // timestamp ({ unix, style }) and a space.
      replaceBeforeCaretWithTimestamp(count, timestamp, options) {
        run((tr, state) => {
          const { from } = state.selection;
          const start = Math.max(from - count, state.selection.$from.start());
          const node = schema.nodes.timestamp.create({ unix: String(timestamp.unix), style: timestamp.style ?? '' });
          return tr.replaceWith(start, from, Fragment.from([node, schema.text(' ')]));
        }, options);
      },
      // Replaces the `count` characters before the cursor (e.g. a ":smi" being completed).
      replaceBeforeCaret(count, text, options) {
        run((tr, state) => {
          const { from } = state.selection;
          return tr.insertText(text, Math.max(from - count, state.selection.$from.start()), from);
        }, options);
      },
      removeAttachment(id) {
        run((tr, state) => {
          const positions = [];
          state.doc.descendants((node, pos) => {
            if (node.type === schema.nodes.attachment && node.attrs.id === id) positions.push([pos, node.nodeSize]);
          });
          positions.reverse().forEach(([pos, size]) => tr.delete(pos, pos + size));
          return positions.length ? tr : null;
        }, { focus: false });
      },
    };
    return handle;
  })();
  useImperativeHandle(ref, () => handleRef.current, []);

  return <div ref={mountRef} className={props.className} />;
});

export default MessageEditor;
