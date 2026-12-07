/** Pläne mit Schritten, die die Person und der Assistent gemeinsam abarbeiten. Sie gehören zu einem Projekt. */

export type PlanStatus = "draft" | "active" | "done";
export type StepStatus = "open" | "active" | "done" | "skipped";

export interface PlanStep {
  id: number;
  planId: number;
  position: number;
  title: string;
  /** Was in diesem Schritt geschieht */
  detail: string;
  /** Woran man erkennt, dass der Schritt erledigt ist */
  criterion: string;
  status: StepStatus;
  /** Was beim Erledigen herauskam */
  result: string;
  completedAt: string | null;
}

export interface Plan {
  id: number;
  projectId: number;
  title: string;
  goal: string;
  status: PlanStatus;
  createdAt: string;
  updatedAt: string;
  steps: PlanStep[];
}

export interface StepInput {
  title: string;
  detail: string;
  criterion: string;
}

/** Grenzen wie im Backend */
export const PLAN_LIMITS = { title: 120, goal: 600, detail: 800, criterion: 300, steps: 20 } as const;

const finished = (s: PlanStep) => s.status === "done" || s.status === "skipped";

/** Erledigte und übersprungene Schritte */
export const stepsDone = (plan: Plan) => plan.steps.filter(finished).length;

/** Der Schritt, an dem es weitergeht: der aktive, sonst der erste offene */
export const currentStep = (plan: Plan): PlanStep | undefined => plan.steps.find((s) => s.status === "active") ?? plan.steps.find((s) => s.status === "open");

/** Anteil der erledigten Schritte, 0 bis 1 */
export const progressOf = (plan: Plan) => (plan.steps.length === 0 ? 0 : stepsDone(plan) / plan.steps.length);

/** Der Plan, der beim Öffnen eines Projekts gezeigt wird: der erste laufende oder Entwurf, sonst nichts */
export const defaultPlan = (plans: Plan[]): Plan | undefined => plans.find((p) => p.status !== "done");
