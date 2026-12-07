import { useEffect, useMemo, useState } from "react";
import { ArrowDown, ArrowUp, Check, ChevronDown, ListChecks, Minus, Pencil, Plus, Trash2, X } from "lucide-react";
import { addPlanStep, deletePlan, deletePlanStep, movePlanStep, setPlanStepStatus, startPlan, updatePlan, updatePlanStep } from "../../lib/api/plans";
import { PLAN_LIMITS, currentStep, progressOf, stepsDone, type Plan, type PlanStep, type StepInput } from "../../lib/plans";
import { Button } from "../ui/Button";
import { ConfirmDialog } from "../ui/ConfirmDialog";
import { ResizeHandle } from "../ui/ResizeHandle";
import { Select } from "../ui/Select";
import { useResizable } from "../../lib/useResizable";
import { SecondaryButton } from "../ui/SecondaryButton";
import "./PlanPanel.css";

interface PlanPanelProps {
  plans: Plan[];
  /** Der gezeigte Plan */
  plan: Plan;
  onSelect: (id: number) => void;
  onClose: () => void;
  /** Der Assistent arbeitet gerade: Knöpfe, die ihm eine Nachricht schicken, warten */
  busy: boolean;
  /** Der Entwurf wurde gestartet: der Assistent beginnt mit dem ersten Schritt */
  onStarted: (plan: Plan) => void;
  /** „Weiter mit Schritt n“ */
  onContinue: (plan: Plan, step: PlanStep, number: number) => void;
  /** „Als Seite ablegen“ */
  onArchive: (plan: Plan) => void;
}

const EMPTY: StepInput = { title: "", detail: "", criterion: "" };

/** Ein Schritt im Bearbeiten: Titel, Beschreibung, Erledigt-Kriterium. */
function StepForm({ initial, submit, onCancel }: { initial: StepInput; submit: (input: StepInput) => Promise<void>; onCancel: () => void }) {
  const [value, setValue] = useState(initial);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (patch: Partial<StepInput>) => setValue((v) => ({ ...v, ...patch }));

  const save = async () => {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      await submit(value);
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  };

  return (
    <form
      className="plan-form"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onCancel())}
    >
      <input className="field-control" aria-label="Titel" placeholder="Titel des Schritts" autoFocus maxLength={PLAN_LIMITS.title} value={value.title} onChange={(e) => set({ title: e.target.value })} />
      <textarea className="field-control" aria-label="Beschreibung" placeholder="Was geschieht in diesem Schritt?" rows={3} maxLength={PLAN_LIMITS.detail} value={value.detail} onChange={(e) => set({ detail: e.target.value })} />
      <input className="field-control" aria-label="Erledigt, wenn" placeholder="Erledigt, wenn …" maxLength={PLAN_LIMITS.criterion} value={value.criterion} onChange={(e) => set({ criterion: e.target.value })} />
      {error && <p className="field-error">{error}</p>}
      <div className="plan-form-actions">
        <SecondaryButton className="sm" onClick={onCancel}>
          Abbrechen
        </SecondaryButton>
        <Button className="sm" type="submit" disabled={saving || !value.title.trim()}>
          Speichern
        </Button>
      </div>
    </form>
  );
}

/**
 * Der Plan am rechten Rand: Ziel, Fortschritt und die Schritte, die die Person und der Assistent gemeinsam abarbeiten. Der
 * Assistent ändert ihn live (beginnt und hakt Schritte ab); die Person kann jeden Schritt selbst ändern, verschieben,
 * abhaken oder überspringen. Ein Entwurf wird hier durchgesehen und gestartet.
 */
export function PlanPanel({ plans, plan, onSelect, onClose, busy, onStarted, onContinue, onArchive }: PlanPanelProps) {
  const resize = useResizable({ name: "plan", initial: 340, min: 280, max: 560, fromRight: true });
  const [open, setOpen] = useState<Set<number>>(new Set());
  const [editing, setEditing] = useState<number | "new" | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);

  const draft = plan.status === "draft";
  const done = plan.status === "done";
  const current = currentStep(plan);
  const finished = stepsDone(plan);
  const hasActive = plan.steps.some((s) => s.status === "active");

  // Ein anderer Plan beginnt mit leerem Zustand
  useEffect(() => {
    setOpen(new Set());
    setEditing(null);
    setRenaming(false);
    setError(null);
  }, [plan.id]);

  // Der aktuelle Schritt ist aufgeklappt, sobald er wechselt
  const currentId = current?.id;
  useEffect(() => {
    if (currentId !== undefined && !draft) setOpen((o) => new Set(o).add(currentId));
  }, [currentId, draft]);

  const toggle = (id: number) =>
    setOpen((o) => {
      const next = new Set(o);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
  };

  const options = useMemo(() => plans.map((p) => ({ value: p.id, label: p.title, hint: p.status === "done" ? "Abgeschlossen" : p.status === "draft" ? "Entwurf" : `${stepsDone(p)}/${p.steps.length}` })), [plans]);

  const start = async () => {
    if (starting || busy) return;
    setStarting(true);
    setError(null);
    try {
      const started = await startPlan(plan.id);
      onStarted(started);
    } catch (e) {
      setError(String(e));
    } finally {
      setStarting(false);
    }
  };

  const nextNumber = current ? plan.steps.indexOf(current) + 1 : 0;

  return (
    <aside className="plan" aria-label="Plan" style={{ width: resize.width, flexBasis: resize.width }}>
      <ResizeHandle {...resize.handle} dragging={resize.dragging} label="Breite des Plans" />
      <header className="plan-head">
        <div className="plan-top">
          {plans.length > 1 ? (
            <Select className="plan-select" size="sm" ariaLabel="Plan wählen" value={plan.id} options={options} onChange={onSelect} />
          ) : (
            <span className="plan-kicker">
              <ListChecks size={14} />
              Plan
            </span>
          )}
          <div className="plan-top-actions">
            <button type="button" className="icon-btn" aria-label="Plan umbenennen" title="Titel und Ziel ändern" onClick={() => setRenaming((r) => !r)}>
              <Pencil size={14} />
            </button>
            <button type="button" className="icon-btn" aria-label="Plan löschen" title="Plan löschen" onClick={() => setDeleting(true)}>
              <Trash2 size={14} />
            </button>
            <button type="button" className="icon-btn" aria-label="Plan ausblenden" title="Ausblenden" onClick={onClose}>
              <X size={15} />
            </button>
          </div>
        </div>

        {renaming ? (
          <RenameForm
            plan={plan}
            onDone={() => setRenaming(false)}
          />
        ) : (
          <>
            <h2 className="plan-title">{plan.title}</h2>
            {plan.goal && <p className="plan-goal">{plan.goal}</p>}
          </>
        )}

        <div className="plan-progress">
          <div className="plan-bar" role="progressbar" aria-valuemin={0} aria-valuemax={plan.steps.length} aria-valuenow={finished} aria-label="Fortschritt">
            <i style={{ width: `${Math.round(progressOf(plan) * 100)}%` }} />
          </div>
          <span className="plan-count">{draft ? `Entwurf · ${plan.steps.length} Schritte` : done ? "Abgeschlossen" : `${finished} von ${plan.steps.length}`}</span>
        </div>
      </header>

      <div className="plan-scroll">
        <ol className="plan-steps">
          {plan.steps.map((step, i) => {
            const expanded = open.has(step.id) || editing === step.id;
            const isCurrent = !draft && current?.id === step.id;
            const finishedStep = step.status === "done" || step.status === "skipped";
            return (
              <li key={step.id} className={`plan-step ${step.status}${isCurrent ? " current" : ""}`}>
                <button
                  type="button"
                  className="plan-mark"
                  disabled={draft}
                  aria-label={finishedStep ? `Schritt ${i + 1} wieder öffnen` : `Schritt ${i + 1} als erledigt markieren`}
                  title={draft ? undefined : finishedStep ? "Wieder öffnen" : "Als erledigt markieren"}
                  onClick={() => void run(() => setPlanStepStatus(step.id, finishedStep ? "open" : "done"))}
                >
                  {step.status === "done" ? <Check size={13} strokeWidth={3} /> : step.status === "skipped" ? <Minus size={13} strokeWidth={3} /> : i + 1}
                </button>

                <div className="plan-step-main">
                  {editing === step.id ? (
                    <StepForm
                      initial={{ title: step.title, detail: step.detail, criterion: step.criterion }}
                      submit={async (input) => {
                        await updatePlanStep(step.id, input);
                        setEditing(null);
                      }}
                      onCancel={() => setEditing(null)}
                    />
                  ) : (
                    <>
                      <button type="button" className="plan-step-head" aria-expanded={expanded} onClick={() => toggle(step.id)}>
                        <span className="plan-step-title">{step.title}</span>
                        <ChevronDown size={14} />
                      </button>
                      {!expanded && step.result && <p className="plan-step-sub">{step.result}</p>}
                      {expanded && (
                        <div className="plan-step-body">
                          {step.detail && <p>{step.detail}</p>}
                          {step.criterion && (
                            <p className="plan-note">
                              <span>Erledigt, wenn</span> {step.criterion}
                            </p>
                          )}
                          {step.result && (
                            <p className="plan-note result">
                              <span>Ergebnis</span> {step.result}
                            </p>
                          )}
                          <div className="plan-step-actions">
                            <button type="button" className="plan-act" onClick={() => setEditing(step.id)}>
                              <Pencil size={12} />
                              Bearbeiten
                            </button>
                            {!draft && !finishedStep && (
                              <button type="button" className="plan-act" onClick={() => void run(() => setPlanStepStatus(step.id, "skipped"))}>
                                <Minus size={12} />
                                Überspringen
                              </button>
                            )}
                            <span className="spacer" />
                            <button type="button" className="icon-btn" aria-label="Nach oben" title="Nach oben" disabled={i === 0} onClick={() => void run(() => movePlanStep(step.id, -1))}>
                              <ArrowUp size={13} />
                            </button>
                            <button type="button" className="icon-btn" aria-label="Nach unten" title="Nach unten" disabled={i === plan.steps.length - 1} onClick={() => void run(() => movePlanStep(step.id, 1))}>
                              <ArrowDown size={13} />
                            </button>
                            <button type="button" className="icon-btn danger" aria-label="Schritt löschen" title="Schritt löschen" disabled={plan.steps.length <= 1} onClick={() => void run(() => deletePlanStep(step.id))}>
                              <Trash2 size={13} />
                            </button>
                          </div>
                        </div>
                      )}
                    </>
                  )}
                </div>
              </li>
            );
          })}

          {editing === "new" && (
            <li className="plan-step new">
              <span className="plan-mark ghost" aria-hidden>
                <Plus size={13} />
              </span>
              <div className="plan-step-main">
                <StepForm
                  initial={EMPTY}
                  submit={async (input) => {
                    await addPlanStep(plan.id, null, input);
                    setEditing(null);
                  }}
                  onCancel={() => setEditing(null)}
                />
              </div>
            </li>
          )}
        </ol>

        {editing !== "new" && plan.steps.length < PLAN_LIMITS.steps && (
          <button type="button" className="plan-add" onClick={() => setEditing("new")}>
            <Plus size={14} />
            Schritt hinzufügen
          </button>
        )}

        {error && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
      </div>

      {(draft || done || (current && !hasActive)) && (
        <footer className="plan-foot">
          {draft ? (
            <Button disabled={busy || starting} onClick={() => void start()}>
              Plan starten
            </Button>
          ) : done ? (
            <SecondaryButton disabled={busy} onClick={() => onArchive(plan)}>
              Als Seite ablegen
            </SecondaryButton>
          ) : (
            current && (
              <Button disabled={busy} onClick={() => onContinue(plan, current, nextNumber)}>
                {finished === 0 ? "Mit Schritt 1 beginnen" : `Weiter mit Schritt ${nextNumber}`}
              </Button>
            )
          )}
        </footer>
      )}

      {deleting && (
        <ConfirmDialog
          title="Plan löschen?"
          message={`„${plan.title}“ wird mit allen Schritten gelöscht. Chats und Dokumentation bleiben erhalten.`}
          onConfirm={() => {
            setDeleting(false);
            void run(() => deletePlan(plan.id));
          }}
          onCancel={() => setDeleting(false)}
        />
      )}
    </aside>
  );
}

/** Titel und Ziel eines Plans ändern. */
function RenameForm({ plan, onDone }: { plan: Plan; onDone: () => void }) {
  const [title, setTitle] = useState(plan.title);
  const [goal, setGoal] = useState(plan.goal);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    try {
      await updatePlan(plan.id, title, goal);
      onDone();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <form
      className="plan-form head"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onDone())}
    >
      <input className="field-control" aria-label="Titel des Plans" autoFocus maxLength={PLAN_LIMITS.title} value={title} onChange={(e) => setTitle(e.target.value)} />
      <textarea className="field-control" aria-label="Ziel" placeholder="Ziel" rows={2} maxLength={PLAN_LIMITS.goal} value={goal} onChange={(e) => setGoal(e.target.value)} />
      {error && <p className="field-error">{error}</p>}
      <div className="plan-form-actions">
        <SecondaryButton className="sm" onClick={onDone}>
          Abbrechen
        </SecondaryButton>
        <Button className="sm" type="submit" disabled={!title.trim()}>
          Speichern
        </Button>
      </div>
    </form>
  );
}
