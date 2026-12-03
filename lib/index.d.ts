export interface LumoraObservation {
  ok: boolean;
  elapsed_ms: number;
  text: string;
  parts: Record<string, unknown>;
}

export interface LumoraInvariants {
  verts: number;
  faces: number;
  watertight: boolean;
  non_manifold_edges: number;
  boundary_edges: number;
  genus: number;
  volume: number;
}

export interface EvalOptions {
  dialect?: "pipe" | "compact";
  strict?: boolean;
}

export interface ExportOptions extends EvalOptions {
  part?: string;
  size?: number;
}

export interface SpecOptions {
  dialect?: "pipe" | "compact";
  gbnf?: boolean;
}

export class LumoraSession {
  eval(code: string, opts?: EvalOptions): LumoraObservation;
  inspect(): LumoraObservation;
  tx(action: "checkpoint" | "rollback" | "undo" | "reset", tag?: string): string;
  exportBytes(
    format: "glb" | "step" | "stp" | "3mf" | "stl" | "obj" | "svg" | "png",
    opts?: { part?: string; size?: number }
  ): Uint8Array;
  invariants(part?: string): LumoraInvariants;
  free(): void;
}

export interface LumoraEngine {
  spec(opts?: SpecOptions): string;
  createSession(): LumoraSession;
}

export function loadLumora(wasmSource?: string | URL | Uint8Array | ArrayBuffer): Promise<LumoraEngine>;
export function evalPipe(code: string, opts?: EvalOptions): Promise<LumoraObservation>;
export function exportMesh(
  code: string,
  format?: "glb" | "step" | "stp" | "3mf" | "stl" | "obj" | "svg" | "png",
  opts?: ExportOptions
): Promise<Uint8Array>;
export function renderPng(code: string, size?: number, opts?: EvalOptions): Promise<Uint8Array>;
export function drawSvg(code: string, opts?: EvalOptions): Promise<string>;
export function getSpec(opts?: SpecOptions): Promise<string>;
