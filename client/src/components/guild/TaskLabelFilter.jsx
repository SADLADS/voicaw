import React, { useEffect, useRef, useState } from 'react';
import { Icon } from '../Icon';
import { faCheck, faChevronDown } from '@fortawesome/free-solid-svg-icons';
import { TaskLabel } from './TaskBits';
import { t } from '../../i18n';

// The board toolbar's label filter: tasks with any of the picked labels (with the All / Open /
// Assigned to me filter). Its button shows the first pick and how many more.
export default function TaskLabelFilter({ labels, selected, onChange }) {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);

  useEffect(() => {
    if (!open) return undefined;
    const onDown = (e) => {
      if (!ref.current?.contains(e.target)) setOpen(false);
    };
    const onKey = (e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    };
    document.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [open]);

  const picked = labels.filter((l) => selected.has(l.id));
  const toggle = (id) => {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    onChange(next);
  };

  return (
    <div className="task-label-filter" ref={ref}>
      <button
        type="button"
        className={`task-label-filter-button${picked.length ? ' active' : ''}`}
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => setOpen((o) => !o)}
      >
        <span>{picked.length ? t('guilds.tasks.labels.filterOn') : t('guilds.tasks.labels.filter')}</span>
        {picked.length > 0 && <TaskLabel label={picked[0]} />}
        {picked.length > 1 && <span className="task-label-more">{t('guilds.tasks.labels.more', { count: picked.length - 1 })}</span>}
        <Icon icon={faChevronDown} className="task-label-filter-caret" />
      </button>
      {open && (
        <div className="task-label-picker task-label-filter-menu" role="dialog" aria-label={t('guilds.tasks.labels.filter')}>
          <ul className="task-label-options">
            {labels.map((label) => {
              const on = selected.has(label.id);
              return (
                <li key={label.id} className="task-label-option-row">
                  <label className={`task-label-option${on ? ' on' : ''}`}>
                    <input type="checkbox" checked={on} onChange={() => toggle(label.id)} />
                    <span className="task-label-box" aria-hidden="true">{on && <Icon icon={faCheck} />}</span>
                    <TaskLabel label={label} />
                  </label>
                </li>
              );
            })}
          </ul>
          {picked.length > 0 && (
            <button type="button" className="task-link-button task-label-filter-clear" onClick={() => onChange(new Set())}>
              {t('guilds.tasks.labels.clearFilter')}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
