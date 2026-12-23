import React from 'react';
import { Icon } from '../Icon';
import { faCalendar, faCheck, faXmark } from '@fortawesome/free-solid-svg-icons';
import { formatDate, useDateFormat } from '../../utils/dateFormat';
import { dueDateValue, dueStatus } from '../../utils/taskTree';
import { labelStyle } from '../../utils/taskLabels';
import { t } from '../../i18n';

// Small pieces of a task drawn on the board (ListChannelView) and in its details (TaskDetail).

// Due date chip: red when overdue, yellow today or in the next two days.
export function DueChip({ task }) {
  useDateFormat();
  if (!task.due_date) return null;
  const status = dueStatus(task.due_date, { completed: Boolean(task.completed_at) });
  const date = formatDate(dueDateValue(task.due_date));
  const title = status === 'overdue' ? t('guilds.tasks.due.overdueOn', { date })
    : status === 'today' ? t('guilds.tasks.due.todayOn', { date }) : t('guilds.tasks.due.dueOn', { date });
  return (
    <span className={`task-due${status ? ` ${status}` : ''}`} title={title}>
      <Icon icon={faCalendar} />
      {status === 'today' ? t('guilds.tasks.due.today') : date}
    </span>
  );
}

// Beside a date field: how urgent it is ("Overdue", "Due today", "Due soon"), else nothing.
export function DueStatus({ task }) {
  const status = dueStatus(task.due_date, { completed: Boolean(task.completed_at) });
  if (!status) return null;
  const text = { overdue: t('guilds.tasks.due.overdue'), today: t('guilds.tasks.due.dueToday'), soon: t('guilds.tasks.due.soon') }[status];
  return <span className={`task-due-status ${status}`}>{text}</span>;
}

// The round checkbox in front of a task.
export function TaskCheck({ task, disabled, onToggle }) {
  const done = Boolean(task.completed_at);
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={done}
      aria-label={done ? t('guilds.tasks.markNotDone', { title: task.title }) : t('guilds.tasks.markDone', { title: task.title })}
      className={`task-check${done ? ' done' : ''}`}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onToggle();
      }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      {done && <Icon icon={faCheck} />}
    </button>
  );
}

// A label's chip: a dot of its colour and its name on a tint of it (tasks.css). With
// `onRemove`, an × that takes it off the task.
export function TaskLabel({ label, onRemove }) {
  return (
    <span className="task-label" style={labelStyle(label.color)}>
      <span className="task-label-name">{label.name}</span>
      {onRemove && (
        <button
          type="button"
          className="task-label-remove"
          aria-label={t('guilds.tasks.labels.remove', { name: label.name })}
          onClick={onRemove}
        >
          <Icon icon={faXmark} />
        </button>
      )}
    </span>
  );
}

// A row's labels: up to `max` chips, then "+N" (all of their names in its tooltip).
export function TaskLabels({ labels, max }) {
  if (!labels.length) return null;
  const shown = labels.slice(0, max);
  const hidden = labels.length - shown.length;
  const rest = labels.slice(max).map((l) => l.name).join(', ');
  return (
    <span className="task-labels">
      {shown.map((label) => <TaskLabel key={label.id} label={label} />)}
      {hidden > 0 && (
        <span className="task-label-more" title={rest}>
          <span aria-hidden="true">{t('guilds.tasks.labels.more', { count: hidden })}</span>
          <span className="visually-hidden">{t('guilds.tasks.labels.alsoLabelled', { names: rest })}</span>
        </span>
      )}
    </span>
  );
}
