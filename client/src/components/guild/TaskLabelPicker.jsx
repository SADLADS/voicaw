import React, { useEffect, useRef, useState } from 'react';
import { Icon } from '../Icon';
import { faCheck, faChevronLeft, faPen, faPlus } from '@fortawesome/free-solid-svg-icons';
import ConfirmDialog from './ConfirmDialog';
import { TaskLabel } from './TaskBits';
import { COLOR_SWATCHES, colorToHex, hexToColor } from '../../utils/permissions';
import { errorMessage } from '../../utils/guildDisplay';
import {
  MAX_LABEL_NAME, MAX_LABELS_PER_BOARD, MAX_LABELS_PER_TASK, labelNamed, labelStyle, nextLabelColor,
} from '../../utils/taskLabels';
import { t } from '../../i18n';

// Changing a label's name and colour (for every task that has it), or deleting it.
function LabelEditor({ label, labels, usage, board, onBack }) {
  const [name, setName] = useState(label.name);
  const [color, setColor] = useState(label.color);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(null);
  const [confirming, setConfirming] = useState(false);
  const trimmed = name.replace(/\s+/g, ' ').trim();
  const clash = labelNamed(labels, trimmed);
  const taken = clash && clash.id !== label.id;
  const changed = trimmed !== label.name || color !== label.color;

  async function save(e) {
    e.preventDefault();
    if (!trimmed || taken || busy) return;
    if (!changed) {
      onBack();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await board.editLabel(label.id, { name: trimmed, color });
      onBack();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <form className="task-label-editor" onSubmit={save}>
      <button type="button" className="task-label-editor-back" onClick={onBack}>
        <Icon icon={faChevronLeft} /> {t('guilds.tasks.labels.editTitle')}
      </button>
      <label className="task-label-field">
        <span>{t('guilds.tasks.labels.name')}</span>
        <input
          className="form-control form-control-sm"
          maxLength={MAX_LABEL_NAME}
          value={name}
          autoFocus
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      {taken && <p className="task-label-warning">{t('guilds.tasks.labels.nameTaken')}</p>}
      <div className="task-label-field">
        <span id={`task-label-colour-${label.id}`}>{t('guilds.tasks.labels.colour')}</span>
        <div className="task-label-swatches" role="radiogroup" aria-labelledby={`task-label-colour-${label.id}`}>
          {COLOR_SWATCHES.map((swatch) => (
            <button
              key={swatch}
              type="button"
              role="radio"
              aria-checked={color === swatch}
              aria-label={colorToHex(swatch)}
              className={`task-label-swatch${color === swatch ? ' selected' : ''}`}
              style={{ backgroundColor: colorToHex(swatch) }}
              onClick={() => setColor(swatch)}
            />
          ))}
          <label
            className={`task-label-swatch custom${COLOR_SWATCHES.includes(color) ? '' : ' selected'}`}
            title={t('guilds.tasks.labels.customColour')}
          >
            <input
              type="color"
              aria-label={t('guilds.tasks.labels.customColour')}
              value={colorToHex(color)}
              onChange={(e) => setColor(hexToColor(e.target.value))}
            />
          </label>
        </div>
      </div>
      <div className="task-label-preview">
        <span>{t('guilds.tasks.labels.preview')}</span>
        <TaskLabel label={{ id: label.id, name: trimmed || label.name, color }} />
        <span className="task-label-usage">{t('guilds.tasks.labels.usage', { count: usage })}</span>
      </div>
      {error && <p className="error-msg" role="alert">{error}</p>}
      <div className="task-label-editor-buttons">
        <button type="button" className="task-label-delete" onClick={() => setConfirming(true)}>{t('common.delete')}</button>
        <button type="button" className="btn btn-secondary btn-sm" onClick={onBack}>{t('common.cancel')}</button>
        <button type="submit" className="btn btn-primary btn-sm vc-button" disabled={!trimmed || taken || busy}>{t('common.save')}</button>
      </div>
      {confirming && (
        <ConfirmDialog
          title={t('guilds.tasks.labels.deleteTitle')}
          message={usage
            ? t('guilds.tasks.labels.deleteUsed', { name: label.name, count: usage })
            : t('guilds.tasks.labels.deleteUnused', { name: label.name })}
          confirmLabel={t('common.delete')}
          focusConfirm
          onConfirm={async () => {
            await board.removeLabel(label.id);
            onBack();
          }}
          onClose={() => setConfirming(false)}
        />
      )}
    </form>
  );
}

// Choosing a task's labels from its list's: tick to add, untick to take off; typing a name the
// list doesn't have offers to create it (with the next unused colour), and the pencil edits a
// label. Only shown to those with Edit Tasks. `usage`: how many tasks have each label (by id).
export default function TaskLabelPicker({ labels, selected, usage, board, onChange, onClose }) {
  const [query, setQuery] = useState('');
  const [editing, setEditing] = useState(null);
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);
  const ref = useRef(null);

  useEffect(() => {
    const onDown = (e) => {
      // Its own button toggles it (closing here would only open it again).
      if (ref.current?.contains(e.target) || e.target.closest?.('.vc-dialog-backdrop, [data-label-picker-toggle]')) return;
      onClose();
    };
    const onKey = (e) => {
      if (e.key !== 'Escape' || document.querySelector('.vc-dialog-backdrop')) return;
      e.preventDefault();
      e.stopPropagation();
      if (editing) setEditing(null);
      else onClose();
    };
    document.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [onClose, editing]);

  const editingLabel = editing ? labels.find((l) => l.id === editing) : null;
  const q = query.replace(/\s+/g, ' ').trim();
  const matches = labels.filter((l) => !q || l.name.toLocaleLowerCase().includes(q.toLocaleLowerCase()));
  const exact = q ? labelNamed(labels, q) : null;
  const full = selected.length >= MAX_LABELS_PER_TASK;
  const canCreate = q && !exact && [...q].length <= MAX_LABEL_NAME && labels.length < MAX_LABELS_PER_BOARD;

  const toggle = (id) => onChange(selected.includes(id) ? selected.filter((s) => s !== id) : [...selected, id]);

  async function create() {
    if (!canCreate || busy) return;
    setBusy(true);
    setError(null);
    try {
      const label = await board.addLabel({ name: q });
      setQuery('');
      if (!full) onChange([...selected, label.id]);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function onEnter(e) {
    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
    e.preventDefault();
    if (exact) {
      if (selected.includes(exact.id) || !full) toggle(exact.id);
      setQuery('');
    } else {
      create();
    }
  }

  return (
    <div className="task-label-picker" ref={ref} role="dialog" aria-label={t('guilds.tasks.labels.pickerTitle')}>
      {editingLabel ? (
        <LabelEditor
          label={editingLabel}
          labels={labels}
          usage={usage.get(editingLabel.id) ?? 0}
          board={board}
          onBack={() => setEditing(null)}
        />
      ) : (
        <>
          <input
            className="form-control form-control-sm"
            placeholder={t('guilds.tasks.labels.search')}
            aria-label={t('guilds.tasks.labels.search')}
            maxLength={MAX_LABEL_NAME}
            value={query}
            autoFocus
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onEnter}
          />
          <ul className="task-label-options">
            {matches.map((label) => {
              const on = selected.includes(label.id);
              return (
                <li key={label.id} className="task-label-option-row">
                  <label className={`task-label-option${on ? ' on' : ''}`}>
                    <input type="checkbox" checked={on} disabled={!on && full} onChange={() => toggle(label.id)} />
                    <span className="task-label-box" aria-hidden="true">{on && <Icon icon={faCheck} />}</span>
                    <TaskLabel label={label} />
                  </label>
                  <button
                    type="button"
                    className="task-label-edit"
                    aria-label={t('guilds.tasks.labels.edit', { name: label.name })}
                    title={t('common.edit')}
                    onClick={() => setEditing(label.id)}
                  >
                    <Icon icon={faPen} />
                  </button>
                </li>
              );
            })}
            {q && !matches.length && <li className="vc-hint task-label-none">{t('guilds.tasks.labels.noneFound')}</li>}
            {!q && !labels.length && <li className="vc-hint task-label-none">{t('guilds.tasks.labels.empty')}</li>}
          </ul>
          {canCreate && (
            <button type="button" className="task-label-create" disabled={busy} onClick={create}>
              <Icon icon={faPlus} />
              <span>{t('guilds.tasks.labels.create')}</span>
              <span className="task-label" style={labelStyle(nextLabelColor(labels))}><span className="task-label-name">{q}</span></span>
            </button>
          )}
          {q && !exact && labels.length >= MAX_LABELS_PER_BOARD && (
            <p className="vc-hint task-label-none">{t('guilds.tasks.labels.boardFull', { count: MAX_LABELS_PER_BOARD })}</p>
          )}
          {full && <p className="vc-hint task-label-none">{t('guilds.tasks.labels.taskFull', { count: MAX_LABELS_PER_TASK })}</p>}
          {error && <p className="error-msg" role="alert">{error}</p>}
        </>
      )}
    </div>
  );
}
