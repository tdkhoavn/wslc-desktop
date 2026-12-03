// Typed wrappers over the Rust commands in src-tauri/src/commands.rs.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ContainerState =
  | "created" | "running" | "paused" | "restarting" | "removing" | "exited" | "dead" | "unknown";

export interface PublishedPort {
  hostIp: string;
  hostPort: number;
  containerPort: number;
  protocol: string;
}

export interface Container {
  id: string;
  name: string;
  image: string;
  state: ContainerState;
  status: string;
  createdAt: string;
  ports: PublishedPort[];
}

export interface Image {
  id: string;
  repository: string;
  tag: string;
  size: string;
  createdSince: string;
  containers: number | null;
}

export interface Snapshot {
  containers: Container[];
  images: Image[];
}

export interface LogLine {
  source: "stdout" | "stderr";
  timestamp: string | null;
  text: string;
}

export interface RunForm {
  image: string;
  name?: string;
  ports: string[];
  env: string[];
  volumes: string[];
  /** One line as typed; split into arguments with shell-style quoting by the backend. */
  command: string;
}

export interface CmdError {
  code: string | null;
  message: string;
}

export type Environment =
  | { status: "ok"; version: string }
  | { status: "notInstalled" }
  | { status: "tooOld"; version: string; minimum: string }
  | { status: "error"; message: string };

export type ContainerAction = "start" | "stop" | "restart" | "kill";

export type SessionState = "running" | "stopped";

export function errorMessage(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as CmdError).message);
  return String(e);
}

export function imageRef(i: Image): string {
  return i.repository === "<none>" || i.tag === "<none>" ? i.id : `${i.repository}:${i.tag}`;
}

export const api = {
  environment: () => invoke<Environment>("environment"),
  /** Never starts the Session. */
  sessionState: () => invoke<SessionState>("session_state"),
  startSession: () => invoke<void>("session_start"),
  stopSession: () => invoke<void>("session_stop"),
  /** Starts the Session if it is stopped: only call while it is running. */
  snapshot: () => invoke<Snapshot>("snapshot"),
  containerAction: (id: string, action: ContainerAction) => invoke<void>("container_action", { id, action }),
  removeContainer: (id: string, force: boolean) => invoke<void>("remove_container", { id, force }),
  removeImage: (reference: string, force: boolean) => invoke<void>("remove_image", { reference, force }),
  inspect: (id: string) => invoke<unknown>("inspect", { id }),
  run: (form: RunForm) => invoke<string>("run_container", { form }),
  /** The arguments a command line splits into; rejects on an unterminated quote. */
  previewCommand: (line: string) => invoke<string[]>("preview_command", { line }),
  openSettingsFile: () => invoke<void>("open_settings_file"),
  runWslUpdate: () => invoke<void>("run_wsl_update"),

  pull(reference: string, onLine: (l: LogLine) => void): Promise<void> {
    const ch = new Channel<LogLine>();
    ch.onmessage = onLine;
    return invoke<void>("pull_image", { reference, onLine: ch });
  },

  /** Follows a container's logs; resolves to a function that stops the stream. */
  async followLogs(id: string, onLines: (ls: LogLine[]) => void): Promise<() => void> {
    const ch = new Channel<LogLine[]>();
    ch.onmessage = onLines;
    const stream = await invoke<number>("logs_start", { id, onLines: ch });
    return () => void invoke("stream_stop", { stream });
  },

  /**
   * Opens an interactive terminal (`exec -it`) running `command` in a running container.
   * `onOutput` gets raw terminal bytes; `onExit` gets the exit code once the process ends.
   */
  async openTerminal(
    id: string,
    command: string,
    size: { rows: number; cols: number },
    onOutput: (bytes: Uint8Array) => void,
    onExit: (code: number | null) => void,
  ): Promise<Terminal> {
    const out = new Channel<ArrayBuffer | number[]>();
    out.onmessage = (b) => onOutput(b instanceof ArrayBuffer ? new Uint8Array(b) : Uint8Array.from(b));
    const exit = new Channel<number | null>();
    exit.onmessage = onExit;
    const terminal = await invoke<number>("terminal_start", { id, command, ...size, onOutput: out, onExit: exit });
    return {
      write: (data) => invoke<void>("terminal_write", { terminal, data }),
      resize: (rows, cols) => invoke<void>("terminal_resize", { terminal, rows, cols }),
      stop: () => invoke<void>("terminal_stop", { terminal }),
    };
  },

  /** Session State changes pushed by the Rust watcher. */
  onSessionState(cb: (s: SessionState) => void): Promise<UnlistenFn> {
    return listen<SessionState>("session-state", (e) => cb(e.payload));
  },

  /** Snapshots pushed by the Rust watcher whenever the Session changes. */
  onSnapshot(cb: (s: Snapshot | null, err: CmdError | null) => void): Promise<UnlistenFn> {
    return listen<{ Ok?: Snapshot; Err?: CmdError }>("snapshot", (e) => {
      cb(e.payload.Ok ?? null, e.payload.Err ?? null);
    });
  },
};

export interface Terminal {
  write(data: string): Promise<void>;
  resize(rows: number, cols: number): Promise<void>;
  stop(): Promise<void>;
}
