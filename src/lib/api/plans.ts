import { invoke } from "@tauri-apps/api/core";
import { notifyChange } from "../changes";
import { PLAN_LIMITS, type Plan, type PlanStep, type StepInput, type StepStatus } from "../plans";
import { inTauri } from "./runtime";

// Browser-Preview ohne Tauri: dieselben Regeln wie im Backend, aber nur im Speicher.
let previewPlans: Plan[] = [];
let nextPlanId = 1;
let nextStepId = 1;
const now = () => new Date().toISOString().slice(0, 19).replace("T", " ");

function find(planId: number): Plan {
  const plan = previewPlans.find((p) => p.id === planId);
  if (!plan) throw "Plan nicht gefunden.";
  return plan;
}

function findStep(stepId: number): { plan: Plan; step: PlanStep } {
  for (const plan of previewPlans) {
    const step = plan.steps.find((s) => s.id === stepId);
    if (step) return { plan, step };
  }
  throw "Schritt nicht gefunden.";
}

const clone = (plan: Plan): Plan => ({ ...plan, steps: plan.steps.map((s) => ({ ...s })) });

function renumber(plan: Plan) {
  plan.steps.forEach((s, i) => (s.position = i));
}

/** Ein laufender Plan ist abgeschlossen, wenn alle Schritte erledigt oder übersprungen sind. */
function settle(plan: Plan) {
  if (plan.status === "draft") return;
  const all = plan.steps.length > 0 && plan.steps.every((s) => s.status === "done" || s.status === "skipped");
  plan.status = all ? "done" : "active";
}

function cleanStep(input: StepInput): StepInput {
  const title = input.title.trim();
  if (!title) throw "Jeder Schritt braucht einen Titel.";
  if (title.length > PLAN_LIMITS.title) throw `Der Titel eines Schritts darf höchstens ${PLAN_LIMITS.title} Zeichen lang sein.`;
  return { title, detail: input.detail.trim().slice(0, PLAN_LIMITS.detail), criterion: input.criterion.trim().slice(0, PLAN_LIMITS.criterion) };
}

const preview = {
  list: async (projectId: number): Promise<Plan[]> => {
    const rank = (p: Plan) => (p.status === "active" ? 0 : p.status === "draft" ? 1 : 2);
    return previewPlans
      .filter((p) => p.projectId === projectId)
      .sort((a, b) => rank(a) - rank(b) || b.id - a.id)
      .map(clone);
  },
  update: async (id: number, title: string, goal: string): Promise<Plan> => {
    const plan = find(id);
    if (!title.trim()) throw "Der Plan braucht einen Titel.";
    Object.assign(plan, { title: title.trim(), goal: goal.trim(), updatedAt: now() });
    return clone(plan);
  },
  start: async (id: number): Promise<Plan> => {
    const plan = find(id);
    if (plan.status === "done") throw "Der Plan ist schon abgeschlossen.";
    plan.status = "active";
    return clone(plan);
  },
  remove: async (id: number): Promise<void> => {
    find(id);
    previewPlans = previewPlans.filter((p) => p.id !== id);
  },
  addStep: async (planId: number, after: number | null, input: StepInput): Promise<Plan> => {
    const plan = find(planId);
    if (plan.steps.length >= PLAN_LIMITS.steps) throw `Ein Plan hat höchstens ${PLAN_LIMITS.steps} Schritte.`;
    const clean = cleanStep(input);
    const at = after === null ? plan.steps.length : plan.steps.findIndex((s) => s.id === after) + 1;
    plan.steps.splice(at, 0, { id: nextStepId++, planId, position: at, ...clean, status: "open", result: "", completedAt: null });
    renumber(plan);
    settle(plan);
    return clone(plan);
  },
  updateStep: async (id: number, input: StepInput): Promise<Plan> => {
    const { plan, step } = findStep(id);
    Object.assign(step, cleanStep(input));
    return clone(plan);
  },
  deleteStep: async (id: number): Promise<Plan> => {
    const { plan } = findStep(id);
    if (plan.steps.length <= 1) throw "Ein Plan braucht mindestens einen Schritt. Lösche stattdessen den Plan.";
    plan.steps = plan.steps.filter((s) => s.id !== id);
    renumber(plan);
    settle(plan);
    return clone(plan);
  },
  moveStep: async (id: number, delta: number): Promise<Plan> => {
    const { plan } = findStep(id);
    const i = plan.steps.findIndex((s) => s.id === id);
    const j = i + Math.sign(delta);
    if (j >= 0 && j < plan.steps.length) {
      [plan.steps[i], plan.steps[j]] = [plan.steps[j], plan.steps[i]];
      renumber(plan);
    }
    return clone(plan);
  },
  setStatus: async (id: number, status: StepStatus, result: string): Promise<Plan> => {
    const { plan, step } = findStep(id);
    if (plan.status === "draft") throw "Der Plan ist noch ein Entwurf. Die Person startet ihn zuerst.";
    if (status === "active") plan.steps.forEach((s) => s.status === "active" && (s.status = "open"));
    const done = status === "done" || status === "skipped";
    step.status = status;
    if (done) step.result = result.trim().slice(0, 600);
    step.completedAt = done ? now() : null;
    settle(plan);
    return clone(plan);
  },
};

/** Nach jeder Änderung laden alle Ansichten mit Plänen neu. */
async function changed<T>(result: Promise<T>): Promise<T> {
  const value = await result;
  notifyChange("plans");
  return value;
}

export const listPlans = (projectId: number): Promise<Plan[]> => (inTauri ? invoke("list_plans", { projectId }) : preview.list(projectId));

export const updatePlan = (id: number, title: string, goal: string): Promise<Plan> => changed(inTauri ? invoke("update_plan", { id, title, goal }) : preview.update(id, title, goal));

/** Aus dem Entwurf wird ein laufender Plan. */
export const startPlan = (id: number): Promise<Plan> => changed(inTauri ? invoke("start_plan", { id }) : preview.start(id));

export const deletePlan = (id: number): Promise<void> => changed(inTauri ? invoke("delete_plan", { id }) : preview.remove(id));

/** Fügt einen Schritt ein: nach `after` (dem Schritt davor), sonst ans Ende. */
export const addPlanStep = (planId: number, after: number | null, input: StepInput): Promise<Plan> =>
  changed(inTauri ? invoke("add_plan_step", { planId, after, input }) : preview.addStep(planId, after, input));

export const updatePlanStep = (id: number, input: StepInput): Promise<Plan> => changed(inTauri ? invoke("update_plan_step", { id, input }) : preview.updateStep(id, input));

export const deletePlanStep = (id: number): Promise<Plan> => changed(inTauri ? invoke("delete_plan_step", { id }) : preview.deleteStep(id));

/** Schiebt einen Schritt um eine Stelle nach oben (-1) oder unten (1). */
export const movePlanStep = (id: number, delta: -1 | 1): Promise<Plan> => changed(inTauri ? invoke("move_plan_step", { id, delta }) : preview.moveStep(id, delta));

export const setPlanStepStatus = (id: number, status: StepStatus, result = ""): Promise<Plan> =>
  changed(inTauri ? invoke("set_plan_step_status", { id, status, result }) : preview.setStatus(id, status, result));

/** Nur für die Vorschau im Browser: legt einen Plan an, wie es sonst der Assistent tut. */
export function seedPreviewPlan(projectId: number, title: string, goal: string, steps: StepInput[], status: Plan["status"] = "draft"): Plan {
  const id = nextPlanId++;
  const plan: Plan = {
    id,
    projectId,
    title,
    goal,
    status,
    createdAt: now(),
    updatedAt: now(),
    steps: steps.map((s, i) => ({ id: nextStepId++, planId: id, position: i, ...s, status: "open" as const, result: "", completedAt: null })),
  };
  previewPlans.push(plan);
  notifyChange("plans");
  return clone(plan);
}
