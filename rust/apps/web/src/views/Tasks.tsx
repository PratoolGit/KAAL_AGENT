import { useEffect, useState } from 'react';
import { api } from '../api';
import type { TaskRow, TaskStep } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, formatTime } from '../components/ui';
import { Icon } from '../icons';

type Tone = 'green' | 'red' | 'cyan' | 'amber';

const tone = (status: string): Tone =>
  status === 'completed' ? 'green' : status === 'failed' ? 'red' : status === 'running' ? 'cyan' : 'amber';

export function TasksView({ notify }: ViewProps) {
  const [tasks, setTasks] = useState<TaskRow[]>([]);
  const [selected, setSelected] = useState<TaskRow | null>(null);
  const [steps, setSteps] = useState<TaskStep[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    void api
      .get<{ tasks: TaskRow[] }>('/tasks?limit=80')
      .then((data) => {
        setTasks(data.tasks);
        if (data.tasks[0]) setSelected(data.tasks[0]);
      })
      .catch((error: Error) => notify(error.message, 'error'))
      .finally(() => setLoading(false));
  }, [notify]);

  useEffect(() => {
    if (!selected) return;
    void api
      .get<{ steps: TaskStep[] }>(`/tasks/${selected.id}`)
      .then((data) => setSteps(data.steps))
      .catch(() => setSteps([]));
  }, [selected]);

  return (
    <div className="grid cols-2" style={{ alignItems: 'start' }}>
      <Panel title="Task history" subtitle="Every agent run is persisted with its steps" tight>
        {loading ? (
          <div className="hint">Loading…</div>
        ) : tasks.length === 0 ? (
          <Empty title="No tasks yet" icon="tasks">
            Run KAAL in Execute mode from Chat and the full plan, tool calls and verification appear
            here.
          </Empty>
        ) : (
          <div className="list">
            {tasks.map((task) => (
              <button
                key={task.id}
                className="list-row"
                style={{
                  textAlign: 'left',
                  cursor: 'pointer',
                  borderColor: selected?.id === task.id ? 'rgba(139,92,246,.4)' : undefined,
                }}
                onClick={() => setSelected(task)}
              >
                <div className="grow">
                  <div className="list-title">{task.objective}</div>
                  <div className="list-meta">
                    {task.mode} · {formatTime(task.createdAt)}
                  </div>
                </div>
                <Badge tone={tone(task.status)}>{task.status}</Badge>
              </button>
            ))}
          </div>
        )}
      </Panel>

      <Panel
        title={selected ? 'Execution timeline' : 'Select a task'}
        subtitle={selected ? selected.objective : 'Steps, tools and verification'}
        tight
      >
        {!selected ? (
          <Empty title="Nothing selected" icon="tasks" />
        ) : (
          <div className="stack">
            <div className="row">
              <Badge tone={tone(selected.status)}>{selected.status}</Badge>
              <Badge tone="violet">{selected.mode}</Badge>
              <span className="hint">{formatTime(selected.updatedAt)}</span>
            </div>
            {selected.error && <div className="banner">{selected.error}</div>}
            <div className="timeline">
              {steps.length === 0 && <div className="hint">No steps recorded for this task.</div>}
              {steps.map((step) => (
                <div className="tl-item" key={step.id}>
                  <div
                    className={`tl-dot ${
                      step.status === 'completed' ? 'ok' : step.status === 'failed' ? 'fail' : 'run'
                    }`}
                  >
                    {step.status === 'completed' ? (
                      <Icon name="check" size={11} />
                    ) : (
                      <Icon name="play" size={10} />
                    )}
                  </div>
                  <div>
                    <div className="tl-title">
                      {step.index + 1}. {step.title}
                    </div>
                    <div className="tl-body">
                      {step.tool && <span className="chip mono">{step.tool}</span>}{' '}
                      {step.error ?? step.output ?? 'pending'}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </Panel>
    </div>
  );
}
